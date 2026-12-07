// Controller navigation for the launcher's page (launcher-v2.md, L2e). The Web Gamepad API gives the
// pad's state each frame; the d-pad and the left stick move focus to the nearest focusable thing in
// that direction, A presses it, B goes back, LB and RB switch tabs, Start opens Settings and Y opens
// the launcher's keyboard for a text field. A on a text field asks Steam for its keyboard under Steam;
// elsewhere (or with Y) the launcher's own keyboard (OnScreenKeyboard in App.tsx) opens. Moving the
// focus over a text field opens nothing: a keyboard takes the focus, so it would trap the pad.
// The logic is plain functions and a class, so bun test drives it with a fake pad; the React hook at
// the bottom only starts the loop.

import { useEffect, useRef } from "react";

/** The buttons the launcher reads, by their index in the Gamepad API's "standard" mapping. */
export const PAD = { a: 0, b: 1, y: 3, lb: 4, rb: 5, start: 9, up: 12, down: 13, left: 14, right: 15 } as const;

/** How far the left stick must lean before it counts as a direction. */
const STICK = 0.6;
/** Holding a direction repeats it: once after the first delay, then every REPEAT_MS. */
const REPEAT_FIRST_MS = 450;
const REPEAT_MS = 120;
/** A direction held when the pad appears never repeats: its hold starts at a time that never comes. */
const HELD_AT_CONNECT = Infinity;

export type Dir = "up" | "down" | "left" | "right";

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A focusable thing on screen: the element and where it is (client pixels). */
export interface NavTarget<E> {
  el: E;
  box: Box;
}

/** A pad as the navigation reads it: which buttons are down and the stick axes. */
export interface PadState {
  pressed: boolean[];
  axes: number[];
}

export function padState(pad: Gamepad): PadState {
  return { pressed: pad.buttons.map((b) => b.pressed), axes: Array.from(pad.axes) };
}

/** The direction the pad asks for now: the d-pad, or the left stick past its threshold. */
export function padDirection(s: PadState): Dir | null {
  if (s.pressed[PAD.up]) return "up";
  if (s.pressed[PAD.down]) return "down";
  if (s.pressed[PAD.left]) return "left";
  if (s.pressed[PAD.right]) return "right";
  const x = s.axes[0] ?? 0;
  const y = s.axes[1] ?? 0;
  if (Math.abs(x) < STICK && Math.abs(y) < STICK) return null;
  if (Math.abs(x) >= Math.abs(y)) return x < 0 ? "left" : "right";
  return y < 0 ? "up" : "down";
}

function center(b: Box): { x: number; y: number } {
  return { x: b.x + b.w / 2, y: b.y + b.h / 2 };
}

/**
 * The index of the box nearest to `from` in direction `dir`, or -1 when none lies that way. The
 * distance along the direction counts once and the sideways offset twice, so a box straight ahead
 * beats one that is nearer but off to the side. `from` itself is never chosen.
 */
export function nearestInDirection(from: Box, boxes: Box[], dir: Dir): number {
  const c = center(from);
  let best = -1;
  let bestScore = Infinity;
  boxes.forEach((b, i) => {
    const d = center(b);
    const dx = d.x - c.x;
    const dy = d.y - c.y;
    const [along, across] =
      dir === "left" ? [-dx, dy] : dir === "right" ? [dx, dy] : dir === "up" ? [-dy, dx] : [dy, dx];
    if (along <= 0) return;
    const score = along + 2 * Math.abs(across);
    if (score < bestScore) {
      best = i;
      bestScore = score;
    }
  });
  return best;
}

/** What the navigation asks of the page. The page implements these (App.tsx). */
export interface NavActions<E> {
  /** The focusable things on screen, in document order. */
  targets(): NavTarget<E>[];
  focused(): E | null;
  focus(el: E): void;
  /** A: press the focused thing. */
  activate(el: E): void;
  /**
   * The combobox the pad is choosing in (a Select whose list is open), or null. While its list is open
   * the up and down directions, A and B go to it as keys (key()), not to the focus.
   */
  choosing(): E | null;
  /** Sends a key to a combobox. */
  key(el: E, key: "ArrowUp" | "ArrowDown" | "Enter" | "Escape"): void;
  isTextField(el: E): boolean;
  /** A on a text field (the focus passing over one does not call this). */
  textField(el: E): void;
  /** Y on a text field: open the launcher's own keyboard for it. */
  keyboard(el: E): void;
  /** B: close what is open (a keyboard, a dialog), or go to the rail. */
  back(): void;
  /** LB (-1) and RB (1): the next tab. */
  tabs(step: 1 | -1): void;
  /** Start: open Settings. */
  settings(): void;
}

/**
 * Turns the pad's state, frame by frame, into focus moves and presses. Directions repeat while held;
 * buttons act on the press only. Call step() once a frame; it returns true when the pad did something.
 */
export class PadNav<E> {
  private prev: PadState | null = null;
  private held: { dir: Dir; since: number; last: number } | null = null;

  constructor(private readonly actions: () => NavActions<E>) {}

  step(pad: PadState | null, now: number): boolean {
    // No pad: forget the old state, so a pad that comes back does not fire on its held buttons.
    if (!pad) {
      this.prev = null;
      this.held = null;
      return false;
    }
    const was = this.prev;
    this.prev = pad;
    let acted = false;
    const a = this.actions();
    const chooser = a.choosing();

    const dir = padDirection(pad);
    if (dir === null) {
      this.held = null;
    } else if (!was) {
      // A direction held when the pad appears moves nothing until the pad sees it released.
      this.held = { dir, since: HELD_AT_CONNECT, last: HELD_AT_CONNECT };
    } else if (!this.held || this.held.dir !== dir) {
      this.held = { dir, since: now, last: now };
      this.direction(dir, chooser);
      acted = true;
    } else if (now - this.held.since >= REPEAT_FIRST_MS && now - this.held.last >= REPEAT_MS) {
      this.held.last = now;
      this.direction(dir, chooser);
      acted = true;
    }

    // Button presses: only where a previous state exists, so a button held at connect does nothing.
    if (was) {
      const edge = (i: number) => pad.pressed[i] === true && was.pressed[i] !== true;
      if (edge(PAD.a)) {
        if (chooser !== null) a.key(chooser, "Enter");
        else this.activate();
        acted = true;
      }
      if (edge(PAD.b)) {
        if (chooser !== null) a.key(chooser, "Escape");
        else a.back();
        acted = true;
      }
      // While a list is open the other buttons leave the page alone.
      if (chooser === null) {
        if (edge(PAD.y)) {
          const cur = a.focused();
          if (cur !== null && a.isTextField(cur)) {
            a.keyboard(cur);
            acted = true;
          }
        }
        if (edge(PAD.lb)) {
          a.tabs(-1);
          acted = true;
        }
        if (edge(PAD.rb)) {
          a.tabs(1);
          acted = true;
        }
        if (edge(PAD.start)) {
          a.settings();
          acted = true;
        }
      }
    }
    return acted;
  }

  /** One direction: into an open list as an arrow key (left and right do nothing there), else a focus move. */
  private direction(dir: Dir, chooser: E | null): void {
    if (chooser === null) {
      this.move(dir);
      return;
    }
    if (dir === "up" || dir === "down") this.actions().key(chooser, dir === "up" ? "ArrowUp" : "ArrowDown");
  }

  private move(dir: Dir): void {
    const a = this.actions();
    const targets = a.targets();
    const first = targets[0];
    if (!first) return;
    const cur = a.focused();
    const at = targets.findIndex((t) => t.el === cur);
    // Nothing focused yet: the first thing on screen gets it.
    if (at < 0) {
      this.focusEl(first.el);
      return;
    }
    const from = targets[at];
    if (!from) return;
    const next = nearestInDirection(from.box, targets.map((t) => t.box), dir);
    const to = next >= 0 ? targets[next] : undefined;
    if (to) this.focusEl(to.el);
  }

  private focusEl(el: E): void {
    const a = this.actions();
    a.focus(el);
  }

  private activate(): void {
    const a = this.actions();
    const cur = a.focused();
    if (cur === null) {
      const first = a.targets()[0];
      if (first) this.focusEl(first.el);
      return;
    }
    a.activate(cur);
    if (a.isTextField(cur)) a.textField(cur);
  }
}

/** A text field: a text input or a text area. */
export type FieldEl = HTMLInputElement | HTMLTextAreaElement;

const TEXT_INPUT_TYPES = new Set(["", "text", "search", "password", "email", "url", "tel", "number"]);

/** What the text-field rule reads from an element. */
export interface FieldInfo {
  tag: string;
  type: string;
  readOnly: boolean;
  disabled: boolean;
}

/**
 * Whether an element takes typed text now. A read-only input does not: Mantine's non-searchable Select
 * is one, and a keyboard opened for it would take the pad's focus and type nothing.
 */
export function isTextInput(f: FieldInfo): boolean {
  if (f.readOnly || f.disabled) return false;
  if (f.tag === "TEXTAREA") return true;
  return f.tag === "INPUT" && TEXT_INPUT_TYPES.has(f.type);
}

export function isTextField(el: HTMLElement): el is FieldEl {
  const input = el as HTMLInputElement;
  return isTextInput({
    tag: el.tagName,
    type: el.tagName === "INPUT" ? input.type : "",
    readOnly: input.readOnly === true,
    disabled: input.disabled === true,
  });
}

/**
 * Sets a text field's value as typing would: through the element's own setter, then an input event,
 * so React's controlled state follows. Setting `.value` directly would leave React's copy behind.
 */
export function setFieldValue(field: FieldEl, value: string): void {
  const proto = field instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

const FOCUSABLE = 'button, a[href], input, textarea, select, [role="tab"], [tabindex]:not([tabindex="-1"])';

/** The visible, enabled focusable things under `root`, in document order. */
export function domTargets(root: ParentNode): NavTarget<HTMLElement>[] {
  const out: NavTarget<HTMLElement>[] = [];
  root.querySelectorAll<HTMLElement>(FOCUSABLE).forEach((el) => {
    if (el.hasAttribute("disabled") || el.getAttribute("aria-disabled") === "true") return;
    const box = visibleBox(el);
    if (box) out.push({ el, box });
  });
  return out;
}

/**
 * Where an element is on screen, or null when it has no size (a hidden panel is display: none). Mantine's
 * segment controls hide their radio inputs at zero size and draw the label beside each one: the input
 * still takes the focus, so the pad uses its label's place.
 */
function visibleBox(el: HTMLElement): Box | null {
  const boxOf = (r: DOMRect): Box | null =>
    r.width > 0 && r.height > 0 ? { x: r.left, y: r.top, w: r.width, h: r.height } : null;
  const own = boxOf(el.getBoundingClientRect());
  if (own) return own;
  if (el instanceof HTMLInputElement && (el.type === "radio" || el.type === "checkbox")) {
    const label = el.labels?.[0];
    return label ? boxOf(label.getBoundingClientRect()) : null;
  }
  return null;
}

/** Where the pad's focus stays: the open keyboard, else the last open dialog, else the page. */
export function focusScope(): ParentNode {
  const keyboard = document.getElementById("launcher-osk");
  if (keyboard) return keyboard;
  const dialogs = document.querySelectorAll<HTMLElement>('[role="dialog"]');
  const last = dialogs[dialogs.length - 1];
  return last ?? document;
}

/** Whether a dialog is open (a Mantine modal is role="dialog"). */
export function dialogOpen(): boolean {
  return document.querySelector('[role="dialog"]') !== null;
}

/** Switches the tab after (or before) the focused one in its tab list, and clicks it. */
export function stepTab(step: 1 | -1): void {
  const lists = Array.from(document.querySelectorAll<HTMLElement>('[role="tablist"]')).filter(
    (l) => l.getClientRects().length > 0,
  );
  const focused = document.activeElement;
  const list = lists.find((l) => focused !== null && l.contains(focused)) ?? lists[0];
  if (!list) return;
  const tabs = Array.from(list.querySelectorAll<HTMLElement>('[role="tab"]'));
  const at = tabs.findIndex((t) => t.getAttribute("aria-selected") === "true");
  const next = tabs[at < 0 ? 0 : at + step];
  next?.click();
}

/**
 * The focus ring, in the gate colour, shown while the pad drives the page. A hidden radio input has no
 * size of its own, so its ring goes on the label drawn beside it.
 */
export const GAMEPAD_CSS =
  "html[data-gamepad] :focus { outline: 3px solid var(--mantine-color-gate-6); outline-offset: 2px; } " +
  'html[data-gamepad] input[type="radio"]:focus + label { outline: 3px solid var(--mantine-color-gate-6); outline-offset: 2px; }';

/** The combobox the pad is choosing in: the focused one whose list is open, else null. */
export function openChooser(): HTMLElement | null {
  const el = document.activeElement;
  if (!(el instanceof HTMLElement)) return null;
  return el.getAttribute("role") === "combobox" && el.getAttribute("aria-expanded") === "true" ? el : null;
}

/**
 * Sends a key to a combobox as a keydown. Mantine reads `code` for the arrows and Enter and `key` for
 * Escape, so both are set. The event bubbles to React's root, where Mantine listens.
 */
export function pressKey(el: HTMLElement, key: "ArrowUp" | "ArrowDown" | "Enter" | "Escape"): void {
  el.dispatchEvent(new KeyboardEvent("keydown", { key, code: key, bubbles: true, cancelable: true }));
}

function connectedPad(): PadState | null {
  for (const pad of navigator.getGamepads()) {
    if (pad && pad.connected) return padState(pad);
  }
  return null;
}

/**
 * Runs the pad navigation for the life of the page. `actions` is read each frame, so the page can
 * pass a new object on every render. The focus ring shows while the pad is in use; a mouse click or
 * a key press hides it again.
 */
export function useGamepadNav(actions: NavActions<HTMLElement>): void {
  const latest = useRef(actions);
  latest.current = actions;
  useEffect(() => {
    const nav = new PadNav<HTMLElement>(() => latest.current);
    const root = document.documentElement;
    const mouseOrKey = () => {
      delete root.dataset.gamepad;
    };
    window.addEventListener("pointerdown", mouseOrKey, true);
    window.addEventListener("keydown", mouseOrKey, true);
    let frame = 0;
    const loop = (now: number) => {
      if (nav.step(connectedPad(), now)) root.dataset.gamepad = "1";
      frame = requestAnimationFrame(loop);
    };
    frame = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("pointerdown", mouseOrKey, true);
      window.removeEventListener("keydown", mouseOrKey, true);
      delete root.dataset.gamepad;
    };
  }, []);
}
