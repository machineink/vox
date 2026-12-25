import { describe, expect, test } from "bun:test";
import {
  describeSentReport,
  accountName,
  describeCrash,
  diagnosticsAttention,
  supportReportUrl,
  changedSections,
  crashHelpVisible,
  accountView,
  describeExit,
  describeUpdate,
  describeUpdateProgress,
  farFromRows,
  farValueOk,
  inputForKeyCode,
  inputLabel,
  INPUTS_MAX,
  moveItem,
  offlineNote,
  startRefusal,
  newProfile,
  packNote,
  percent,
  playButton,
  selectedProfile,
  settingsFarValueOk,
  withInput,
  withoutInput,
  type GameSettings,
  type PackInfo,
  type Profiles,
  type VersionsState,
} from "./api";

describe("describeUpdate", () => {
  test("says the launcher is current when there is no update", () => {
    expect(describeUpdate(null)).toBe("The launcher is up to date.");
  });

  test("names the version on offer", () => {
    expect(describeUpdate({ version: "0.2.0", notes: null })).toBe("Launcher 0.2.0 is available.");
  });

  test("does not depend on the release notes", () => {
    expect(describeUpdate({ version: "0.2.0", notes: "fixes" })).toBe("Launcher 0.2.0 is available.");
  });
});

describe("describeUpdateProgress", () => {
  test("shows a whole percent when the size is known", () => {
    expect(describeUpdateProgress({ downloaded: 425, total: 1000 })).toBe("Downloading 42%");
    expect(describeUpdateProgress({ downloaded: 2000, total: 1000 })).toBe("Downloading 100%");
  });

  test("shows megabytes when the size is not known", () => {
    expect(describeUpdateProgress({ downloaded: 3 * 1024 * 1024, total: null })).toBe("Downloading 3.0 MB");
    expect(describeUpdateProgress({ downloaded: 0, total: 0 })).toBe("Downloading 0.0 MB");
  });
});

const offer = (over: Partial<VersionsState> = {}): VersionsState => ({
  channel: "stable",
  version: { id: "v0.3.0", protocol: 14 },
  installed: [],
  current_installed: false,
  server_protocol: 14,
  compatible: true,
  error: null,
  offline: false,
  ...over,
});

describe("playButton", () => {
  test("waits for the first answer", () => {
    expect(playButton(null, false)).toEqual({ label: "Checking", action: "none", note: null });
  });

  test("offers Install when nothing is installed", () => {
    expect(playButton(offer(), false)).toEqual({ label: "Install", action: "install", note: null });
  });

  test("offers Update when only an older version is installed", () => {
    const state = offer({ installed: ["v0.2.0"] });
    expect(playButton(state, false)).toEqual({ label: "Update", action: "install", note: null });
  });

  test("offers Play when the channel's version is installed", () => {
    const state = offer({ installed: ["v0.3.0"], current_installed: true });
    expect(playButton(state, false)).toEqual({ label: "Play", action: "play", note: null });
  });

  test("an unknown world protocol does not block play", () => {
    const state = offer({ installed: ["v0.3.0"], current_installed: true, server_protocol: null, compatible: null });
    expect(playButton(state, false).action).toBe("play");
  });

  test("a version for other worlds cannot be installed or played", () => {
    const state = offer({ server_protocol: 15, compatible: false });
    const button = playButton(state, false);
    expect(button.action).toBe("none");
    expect(button.note).toContain("protocol 14");
    expect(button.note).toContain("protocol 15");
  });

  test("shows the error when the channel has no version", () => {
    const state = offer({ version: null, error: "this build has no release key" });
    expect(playButton(state, false)).toEqual({
      label: "Not available",
      action: "none",
      note: "this build has no release key",
    });
  });

  test("offers Play for the last started version when vox.fail cannot be reached", () => {
    const state = offer({
      version: { id: "v0.2.0", protocol: null },
      installed: ["v0.2.0"],
      current_installed: true,
      server_protocol: null,
      compatible: null,
      offline: true,
    });
    const button = playButton(state, false);
    expect(button.action).toBe("play");
    expect(button.label).toBe("Play");
    expect(button.note).toContain("v0.2.0");
    expect(button.note).toContain("can't be reached");
    expect(playButton(state, true).action).toBe("none");
  });

  test("does nothing while the game runs", () => {
    const state = offer({ installed: ["v0.3.0"], current_installed: true });
    expect(playButton(state, true).action).toBe("none");
  });
});

describe("describeExit", () => {
  test("is quiet after a clean exit", () => {
    expect(describeExit({ code: 0 })).toBeNull();
  });

  test("names the exit code", () => {
    expect(describeExit({ code: 101 })).toBe("The game stopped (code 101).");
  });

  test("says so when a signal ended the game", () => {
    expect(describeExit({ code: null })).toBe("The game stopped (no exit code).");
  });
});

describe("startRefusal", () => {
  // The words are dl.rs's UPDATE_FIRST and NOT_READY, behind lib.rs's "start failed: ".
  test("knows a start refused because the channel's version is not installed", () => {
    expect(startRefusal("start failed: v0.7.0 is not installed: install the update first")).toBe("update");
  });
  test("knows a start refused because the worlds speak another protocol", () => {
    expect(
      startRefusal("start failed: v0.6.0 speaks protocol 18, the worlds speak 19: it does not match the worlds yet"),
    ).toBe("not-ready");
  });
  test("leaves every other failure to be shown", () => {
    expect(startRefusal("start failed: the entry is refused: not in the manifest")).toBeNull();
    expect(startRefusal("start failed: the game is already running")).toBeNull();
    expect(startRefusal(new Error("no profile is selected"))).toBeNull();
  });
});

describe("offlineNote", () => {
  test("names the version started without the index", () => {
    expect(offlineNote("v0.3.0")).toBe("Offline: starting v0.3.0, the version installed here.");
  });
  test("is nothing for a normal start", () => {
    expect(offlineNote(null)).toBeNull();
    expect(offlineNote("")).toBeNull();
  });
});

describe("crashHelpVisible", () => {
  test("shows after a code other than 0, or a signal", () => {
    expect(crashHelpVisible({ code: 1 }, false)).toBe(true);
    expect(crashHelpVisible({ code: null }, false)).toBe(true);
  });
  test("stays hidden after a clean exit, before any exit and while the game runs", () => {
    expect(crashHelpVisible({ code: 0 }, false)).toBe(false);
    expect(crashHelpVisible(null, false)).toBe(false);
    expect(crashHelpVisible({ code: 1 }, true)).toBe(false);
  });
});

describe("percent", () => {
  test("rounds down and stays in range", () => {
    expect(percent(1, 3)).toBe(33);
    expect(percent(5, 5)).toBe(100);
    expect(percent(9, 5)).toBe(100);
    expect(percent(1, 0)).toBe(0);
  });
});

describe("accountView", () => {
  test("shows Sign in before the first answer and when nobody is signed in", () => {
    expect(accountView(null, false)).toBe("signed-out");
    expect(accountView({ signed_in: false, name: null }, false)).toBe("signed-out");
  });

  test("shows the name and Sign out when signed in", () => {
    expect(accountView({ signed_in: true, name: "Sam" }, false)).toBe("signed-in");
  });

  test("shows Signing in while a sign-in waits, whatever the state", () => {
    expect(accountView({ signed_in: true, name: "Sam" }, true)).toBe("signing-in");
    expect(accountView(null, true)).toBe("signing-in");
  });
});

describe("accountName", () => {
  test("uses the saved name", () => {
    expect(accountName({ signed_in: true, name: " Sam " })).toBe("Sam");
  });

  test("falls back when the name is missing or blank", () => {
    expect(accountName({ signed_in: true, name: null })).toBe("your account");
    expect(accountName({ signed_in: true, name: "  " })).toBe("your account");
  });
});

describe("profile helpers", () => {
  const pack: PackInfo = { hash: "a", id: "cosy-tiles", version: "1", name: "Cosy", protocol_min: 14, protocol_max: 15, builtin: false };

  test("a pack outside the protocol range gets a note, one inside or unknown does not", () => {
    expect(packNote(pack, 14)).toBeNull();
    expect(packNote(pack, 15)).toBeNull();
    expect(packNote(pack, 16)).toBe("may not work with this version");
    expect(packNote(pack, 13)).toBe("may not work with this version");
    expect(packNote(pack, null)).toBeNull();
  });

  test("far values are digits and dots, 1 to 16 of them", () => {
    expect(farValueOk("0")).toBe(true);
    expect(farValueOk("1500")).toBe(true);
    expect(farValueOk("0.5")).toBe(true);
    expect(farValueOk("")).toBe(false);
    expect(farValueOk("1e3")).toBe(false);
    expect(farValueOk("-1")).toBe(false);
    expect(farValueOk("1".repeat(17))).toBe(false);
  });

  test("far rows become an object and the last row of a key wins", () => {
    expect(farFromRows([["march", "0"], ["march_m", "1500"], ["march", "1"]])).toEqual({ march: "1", march_m: "1500" });
    expect(farFromRows([])).toEqual({});
  });

  test("moveItem swaps neighbours and stays in range", () => {
    expect(moveItem(["a", "b", "c"], 0, 1)).toEqual(["b", "a", "c"]);
    expect(moveItem(["a", "b", "c"], 2, -1)).toEqual(["a", "c", "b"]);
    expect(moveItem(["a", "b"], 0, -1)).toEqual(["a", "b"]);
    expect(moveItem(["a", "b"], 1, 1)).toEqual(["a", "b"]);
    expect(moveItem(["a"], 5, 1)).toEqual(["a"]);
  });

  test("the selected profile is found by id; a new profile has no id", () => {
    const book: Profiles = { schema: 1, selected: "b", profiles: [{ ...newProfile(), id: "a" }, { ...newProfile(), id: "b", name: "Beta" }] };
    expect(selectedProfile(book)?.name).toBe("Beta");
    expect(selectedProfile(null)).toBeNull();
    expect(selectedProfile({ ...book, selected: "zz" })).toBeNull();
    expect(newProfile().id).toBe("");
  });
});

describe("the game's input names", () => {
  test("letters, digits and function keys are named as controls.json names them", () => {
    expect(inputForKeyCode("KeyW")).toBe("key:W");
    expect(inputForKeyCode("KeyZ")).toBe("key:Z");
    expect(inputForKeyCode("Digit0")).toBe("key:0");
    expect(inputForKeyCode("F1")).toBe("key:F1");
    expect(inputForKeyCode("F10")).toBe("key:F10");
  });

  test("other keys use the game's names, not the DOM's", () => {
    expect(inputForKeyCode("Escape")).toBe("key:Esc");
    expect(inputForKeyCode("ShiftLeft")).toBe("key:Shift");
    expect(inputForKeyCode("ShiftRight")).toBe("key:Right Shift");
    expect(inputForKeyCode("ControlLeft")).toBe("key:Ctrl");
    expect(inputForKeyCode("ArrowUp")).toBe("key:Up");
    expect(inputForKeyCode("PageDown")).toBe("key:Page Down");
    expect(inputForKeyCode("Backquote")).toBe("key:`");
    expect(inputForKeyCode("Backslash")).toBe("key:\\");
    expect(inputForKeyCode("Space")).toBe("key:Space");
  });

  test("keys the game cannot name are refused", () => {
    for (const code of ["Digit1", "Numpad1", "AltRight", "MetaLeft", "F11", "F0", "KeyWW", "Key1", "ContextMenu", "", "toString", "__proto__"]) {
      expect(inputForKeyCode(code)).toBeNull();
    }
  });

  test("a label drops the kind", () => {
    expect(inputLabel("key:Space")).toBe("Space");
    expect(inputLabel("mouse:Left click")).toBe("Left click");
    expect(inputLabel("key:`")).toBe("`");
  });

  test("an input is added once, up to the limit, and removed by name", () => {
    expect(withInput(undefined, "key:A")).toEqual(["key:A"]);
    expect(withInput(["key:A"], "key:A")).toEqual(["key:A"]);
    expect(withInput(["key:A"], "key:B")).toEqual(["key:A", "key:B"]);
    const full = Array.from({ length: INPUTS_MAX }, (_, i) => `key:F${i + 1}`);
    expect(withInput(full, "key:Z")).toEqual(full);
    expect(withoutInput(["key:A", "key:B"], "key:A")).toEqual(["key:B"]);
    expect(withoutInput(undefined, "key:A")).toEqual([]);
  });

  test("a graphics far value may hold letters", () => {
    expect(settingsFarValueOk("false")).toBe(true);
    expect(settingsFarValueOk("0.5")).toBe(true);
    expect(settingsFarValueOk("")).toBe(false);
    expect(settingsFarValueOk("1 2")).toBe(false);
    expect(settingsFarValueOk("x".repeat(17))).toBe(false);
  });
});

describe("changedSections", () => {
  const base: GameSettings = {
    graphics: { detail: null, intro: null, far: {}, upscaler: null, upscale_quality: null, anti_aliasing: null, sharpness: null, frame_generation: null },
    controls: { version: 1, keyboard: {}, gamepad: {}, settings: { mouse_look: 0.005, stick_look: 2.6, invert_y: false, dead_zone: 0.2, nintendo_confirm: false } },
    voice: { enabled: true, device_in: null, device_out: null, in_gain: 1, out_gain: 1, ptt: false, channel: 0 },
    display: { window: null, fps: null, brightness: null },
  };

  test("nothing edited is nothing to send", () => {
    expect(changedSections(structuredClone(base), base)).toEqual({});
  });

  test("only the edited sections are sent", () => {
    const now = structuredClone(base);
    now.graphics.detail = "mobile";
    expect(changedSections(now, base)).toEqual({ graphics: now.graphics });
    now.voice.ptt = true;
    expect(Object.keys(changedSections(now, base))).toEqual(["graphics", "voice"]);
  });

  test("the display table is sent when it is edited", () => {
    const now = structuredClone(base);
    now.display = { window: "fullscreen", fps: 0, brightness: -0.5 };
    expect(changedSections(now, base)).toEqual({ display: now.display });
  });
});

describe("diagnostics", () => {
  const crash = { time: 5, ended: "panic", commit: "abc", message: "boom", location: "", seen: false };
  test("a crash is described by how the run ended", () => {
    expect(describeCrash(crash)).toBe("The game panicked");
    expect(describeCrash({ ...crash, ended: "device-lost" })).toBe("The graphics device was lost");
    expect(describeCrash({ ...crash, ended: "unknown" })).toBe("Stopped without a clean exit");
  });
  test("the rail asks for a look at unseen crashes and a failed last send", () => {
    const send = { id: "", at: 1, version: "0.8.3", how: "automatic", status: "failed", note: "x" } as const;
    expect(diagnosticsAttention({ crashes: [], sends: [], signedIn: true })).toBe(0);
    expect(diagnosticsAttention({ crashes: [crash, { ...crash, seen: true }], sends: [], signedIn: true })).toBe(1);
    expect(diagnosticsAttention({ crashes: [], sends: [send], signedIn: false })).toBe(1);
    expect(diagnosticsAttention({ crashes: [], sends: [{ ...send, status: "sent" }, send], signedIn: false })).toBe(0);
  });
  test("the report link carries the id the directory kept", () => {
    expect(supportReportUrl("S-0123ABCD")).toBe("https://vox.fail/?report=bug&support=S-0123ABCD");
  });
});

describe("sent reports", () => {
  const r = { id: "S-ABCDEFGH", at: 1_800_000_000, version: "0.8.3", how: "capture", status: "sent", note: "" } as const;
  test("a sent report names its id, how and the version", () => {
    expect(describeSentReport(r)).toBe("S-ABCDEFGH (performance capture · 0.8.3)");
    expect(describeSentReport({ ...r, how: "automatic", version: "unknown" })).toBe("S-ABCDEFGH (sent automatically)");
  });
  test("a failed one says why and has no id", () => {
    expect(describeSentReport({ ...r, id: "", status: "failed", note: "could not reach vox.fail" })).toBe(
      "Not sent (performance capture · 0.8.3): could not reach vox.fail",
    );
  });
});
