// The Settings page's copy of the game's settings files, and the rules the sections use to change
// it. Pure: no calls and no React, so the sections, the page and the tests share one set of rules.
// Rust checks every field again on save (bins/vox-launcher/src/settings.rs).

import { changedSections, farFromRows, type GameSettings } from "../api";

/** The editor's copy: far settings as rows, so a half-typed row can exist. */
export interface Draft {
  settings: GameSettings;
  far: [string, string][];
}

export function draftOf(settings: GameSettings): Draft {
  return { settings, far: Object.entries(settings.graphics.far) };
}

/** The settings the draft stands for, as Rust takes and returns them. */
export function settingsOf(draft: Draft): GameSettings {
  return { ...draft.settings, graphics: { ...draft.settings.graphics, far: farFromRows(draft.far) } };
}

/**
 * `draft` after a new read: a section the player edited stays as edited, the others take what the
 * files say now (the game may have saved them).
 */
export function refreshed(draft: Draft, before: GameSettings, next: GameSettings): Draft {
  const edited = changedSections(settingsOf(draft), before);
  const merged = { ...next, ...edited };
  return { settings: merged, far: edited.graphics ? draft.far : Object.entries(merged.graphics.far) };
}

/** The far settings the page has a control for. The other keys are listed as text. */
export const FAR_CONTROLS = ["far", "view_m", "march", "far_kbps", "far_mb", "tex", "water", "haze", "clouds", "cloud_shadows"];

/**
 * What each detail sets those far settings to when the file says nothing (vox-world's
 * `Profile::detail`, crates/vox-world/src/detail.rs). Automatic is the native profile, Desktop.
 */
export const PRESET_FAR: Record<string, Record<string, string>> = {
  desktop: { far: "1", march: "0", view_m: "128", far_kbps: "4000", far_mb: "64", tex: "512", water: "2", haze: "0", clouds: "2", cloud_shadows: "1" },
  browser: { far: "1", march: "0", view_m: "64", far_kbps: "768", far_mb: "16", tex: "256", water: "1", haze: "0", clouds: "1", cloud_shadows: "0" },
  deck: { far: "1", march: "0", view_m: "96", far_kbps: "2000", far_mb: "64", tex: "256", water: "1", haze: "0", clouds: "1", cloud_shadows: "0" },
  mobile: { far: "1", march: "0", view_m: "32", far_kbps: "384", far_mb: "8", tex: "128", water: "0", haze: "0", clouds: "0", cloud_shadows: "0" },
};

/** The preset values for a detail; Automatic (null) shows Desktop's. */
export function presetFar(detail: string | null): Record<string, string> {
  return PRESET_FAR[detail ?? "desktop"] ?? PRESET_FAR.desktop ?? {};
}

/**
 * The value of a far control as the file says it, in the form the control shows (`1`/`0` for a
 * switch, digits for a number). A value the control cannot show is not returned: the list of
 * other far settings keeps it, and the control shows the preset.
 */
function controlValue(key: string, value: string): string | null {
  switch (key) {
    case "far":
    case "march":
    case "haze":
    case "cloud_shadows": {
      const v = value.toLowerCase();
      if (["1", "true", "on"].includes(v)) return "1";
      if (["0", "false", "off"].includes(v)) return "0";
      return null;
    }
    case "view_m": {
      if (!/^\d+(\.\d+)?$/.test(value)) return null;
      const n = Number(value);
      return n >= 16 && n <= 256 ? String(n) : null;
    }
    case "far_kbps":
      return /^\d+$/.test(value) && Number(value) >= 16 && Number(value) <= 8000 ? String(Number(value)) : null;
    case "far_mb":
      return /^\d+$/.test(value) && Number(value) >= 1 && Number(value) <= 256 ? String(Number(value)) : null;
    case "tex":
      return /^\d+$/.test(value) && ["256", "512", "1024"].includes(String(Number(value))) ? String(Number(value)) : null;
    case "water":
      return /^\d+$/.test(value) && ["0", "1", "2"].includes(String(Number(value))) ? String(Number(value)) : null;
    case "clouds":
      return /^\d+$/.test(value) && ["0", "1", "2", "3"].includes(String(Number(value))) ? String(Number(value)) : null;
    default:
      return null;
  }
}

/** The last row for `key`, or -1. A repeated key keeps its last row (farFromRows). */
function lastRow(rows: [string, string][], key: string): number {
  for (let i = rows.length - 1; i >= 0; i--) if (rows[i]?.[0] === key) return i;
  return -1;
}

/** The value a far control shows: the file's, when the control can show it, else the preset's. */
export function farShown(rows: [string, string][], key: string, detail: string | null): string {
  const i = lastRow(rows, key);
  const own = i < 0 ? null : controlValue(key, rows[i]?.[1] ?? "");
  return own ?? presetFar(detail)[key] ?? "";
}

/**
 * `rows` with `key` set to `value` (one row, where the key's last row was), or with every row for
 * `key` removed when `value` is undefined.
 */
export function farSet(rows: [string, string][], key: string, value: string | undefined): [string, string][] {
  const last = lastRow(rows, key);
  const kept = rows.filter(([k]) => k !== key);
  if (value === undefined) return kept;
  if (last < 0) return [...kept, [key, value]];
  // the key's row goes back where its last row was, among the rows that stay
  const before = rows.slice(0, last).filter(([k]) => k !== key).length;
  return [...kept.slice(0, before), [key, value], ...kept.slice(before)];
}

/** Whether row `i` is listed as text: a key without a control, a repeated key, or a value the control cannot show. */
export function farListed(rows: [string, string][], i: number): boolean {
  const row = rows[i];
  if (!row) return false;
  const [key, value] = row;
  if (!FAR_CONTROLS.includes(key)) return true;
  if (lastRow(rows, key) !== i) return true;
  return controlValue(key, value) === null;
}

/** The draft with a controls action's entry on one device replaced. */
export function withKeyboard(d: Draft, action: string, change: (list: string[] | undefined) => string[]): Draft {
  const keyboard = { ...d.settings.controls.keyboard, [action]: change(d.settings.controls.keyboard[action]) };
  return { ...d, settings: { ...d.settings, controls: { ...d.settings.controls, keyboard } } };
}

export function withPad(d: Draft, action: string, change: (list: string[] | undefined) => string[]): Draft {
  const gamepad = { ...d.settings.controls.gamepad, [action]: change(d.settings.controls.gamepad[action]) };
  return { ...d, settings: { ...d.settings, controls: { ...d.settings.controls, gamepad } } };
}

/** `d` with the action's entry for one device deleted, so the game's own inputs stand again. */
export function withoutAction(d: Draft, device: "keyboard" | "gamepad", action: string): Draft {
  const table = { ...d.settings.controls[device] };
  delete table[action];
  return { ...d, settings: { ...d.settings, controls: { ...d.settings.controls, [device]: table } } };
}

/** `d` with every action's entries deleted on both devices: the game's own inputs for all. */
export function withoutAllActions(d: Draft): Draft {
  return { ...d, settings: { ...d.settings, controls: { ...d.settings.controls, keyboard: {}, gamepad: {} } } };
}
