// Stream's page and settings helpers (api.ts): how a switch reads the file, what the
// Before-you-launch checklist says, and the names the page shows. The avatar's own defaults are the
// ones configure.rs uses when a key is absent.

import { describe, expect, test } from "bun:test";
import {
  AVATAR_BACKGROUNDS,
  AVATAR_FRAMINGS,
  AVATAR_GATE,
  AVATAR_LIP_MODES,
  avatarChecklist,
  avatarStatus,
  backgroundLabel,
  fileNumber,
  flagOn,
  framingLabel,
  isNoAvatarBuild,
  modelLabel,
  type AvatarSettings,
  type PlayButton,
  type VersionsState,
  webcamSizeOptions,
} from "./api";

function settings(values: Record<string, string>, extra: Partial<AvatarSettings> = {}): AvatarSettings {
  return { found: true, values, vowels: false, running: false, ...extra };
}

describe("flagOn", () => {
  test("a flag on by default is on unless the file says false", () => {
    expect(flagOn({}, "hud", true)).toBe(true);
    expect(flagOn({ hud: "false" }, "hud", true)).toBe(false);
    expect(flagOn({ hud: "true" }, "hud", true)).toBe(true);
  });

  test("a flag off by default is on only when the file says true", () => {
    expect(flagOn({}, "webcam", false)).toBe(false);
    expect(flagOn({ webcam: "true" }, "webcam", false)).toBe(true);
    expect(flagOn({ webcam: "yes" }, "webcam", false)).toBe(false);
  });
});

describe("the checklist (mock 2)", () => {
  test("an empty file says what is not set and that the webcam is off", () => {
    const rows = avatarChecklist(settings({}));
    expect(rows.map((r) => [r.label, r.state])).toEqual([
      ["Microphone", "not set"],
      ["Picture", "not set"],
      ["Twitch channel", "not set"],
      ["Webcam output", "off"],
    ]);
    expect(rows[0]?.detail).toBe("the default device · no gate saved, vowels not calibrated");
  });

  test("a set microphone shows its gate and calibrated vowels", () => {
    const rows = avatarChecklist(settings({ mic: "Blue Yeti", gate_db: "-42" }, { vowels: true }));
    expect(rows[0]).toEqual({
      label: "Microphone",
      state: "set",
      detail: "Blue Yeti · gate -42 dB, vowels calibrated",
    });
  });

  test("the picture needs both background and framing", () => {
    expect(avatarChecklist(settings({ background: "green" }))[1]?.state).toBe("not set");
    expect(avatarChecklist(settings({ background: "", framing: "0" }))[1]?.state).toBe("not set");
    const rows = avatarChecklist(settings({ background: "green", framing: "0" }));
    expect(rows[1]).toEqual({ label: "Picture", state: "set", detail: "Green background, Head framing" });
  });

  test("the webcam row is on when the file says so", () => {
    expect(avatarChecklist(settings({ webcam: "true" }))[3]?.state).toBe("on");
  });
});

describe("the settings file's numbers", () => {
  test("a number reads as a number; absent, empty or text reads as not set", () => {
    expect(fileNumber("-42")).toBe(-42);
    expect(fileNumber(undefined)).toBeNull();
    expect(fileNumber("")).toBeNull();
    expect(fileNumber("abc")).toBeNull();
    expect(fileNumber("nan")).toBeNull();
    expect(fileNumber("Infinity")).toBeNull();
  });
});

describe("the Stream page's pins", () => {
  test("the lists match the names avatar_settings.rs checks (its KEYS list)", () => {
    expect(AVATAR_BACKGROUNDS.map((b) => b.value)).toEqual(["green", "magenta", "studio", "transparent"]);
    expect(AVATAR_FRAMINGS.map((f) => f.value)).toEqual(["0", "1", "2"]);
    expect(AVATAR_LIP_MODES).toEqual(["Visemes", "Detailed", "Flap", "Volume", "Chatter"]);
  });

  test("the slider's range lies inside the range Rust accepts on save (gate_db -80 to -10)", () => {
    expect(AVATAR_GATE.min).toBeGreaterThanOrEqual(-80);
    expect(AVATAR_GATE.max).toBeLessThanOrEqual(-10);
    expect(AVATAR_GATE.min).toBeLessThan(AVATAR_GATE.max);
  });

  test("an unavailable system is recognised from Rust's refusal, and nothing else", () => {
    expect(isNoAvatarBuild("there is no Stream build for this system")).toBe(true);
    expect(isNoAvatarBuild(new Error("an install is running"))).toBe(false);
  });

  test("the status line speaks of the avatar, not the game", () => {
    const none: PlayButton = { label: "Not available", action: "none", note: null };
    const play: PlayButton = { label: "Play", action: "play", note: null };
    const install: PlayButton = { label: "Install", action: "install", note: null };
    const up = { offline: false, version: { id: "0.5.1" } } as VersionsState;
    expect(avatarStatus(null, false, none, true)).toBe("Not available on this system");
    expect(avatarStatus(up, true, { label: "Playing", action: "none", note: null }, false)).toBe("Stream is running.");
    expect(avatarStatus(null, false, none, false)).toBe("Checking for the latest version…");
    expect(avatarStatus({ offline: true } as VersionsState, false, play, false)).toBe("Offline");
    expect(avatarStatus(up, false, play, false)).toBe("Up to date");
    expect(avatarStatus(up, false, install, false)).toBe("Install 0.5.1");
  });
});

describe("names the page shows", () => {
  test("a model is shown by its name without the folder or the extension", () => {
    expect(modelLabel("models/brain.glb")).toBe("brain");
    expect(modelLabel("dog.glb")).toBe("dog");
    expect(modelLabel(undefined)).toBe("the first model");
  });

  test("backgrounds and framings take their labels, and an unknown name is shown as it is", () => {
    expect(backgroundLabel("transparent")).toBe("Clear");
    expect(backgroundLabel("odd")).toBe("odd");
    expect(backgroundLabel(undefined)).toBe("not set");
    expect(framingLabel("2")).toBe("Full");
    expect(framingLabel(undefined)).toBe("not set");
  });
});

describe("the camera size choices", () => {
  test("offers three sizes and keeps a size the file holds", () => {
    expect(webcamSizeOptions(undefined).map((o) => o.value)).toEqual(["854x480", "1280x720", "1920x1080"]);
    expect(webcamSizeOptions("1280x720")).toHaveLength(3);
    expect(webcamSizeOptions("1024x576").map((o) => o.value)).toContain("1024x576");
  });
});
