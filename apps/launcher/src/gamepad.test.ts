// Drives the controller navigation with a fake pad and fake focusable things (no DOM in bun test):
// the focus moves in a grid and a column, the presses, the held-direction repeat and the text-field
// hand-off.

import { describe, expect, test } from "bun:test";
import {
  GAMEPAD_CSS,
  PAD,
  PadNav,
  nearestInDirection,
  padDirection,
  padState,
  isTextInput,
  type Box,
  type NavActions,
  type PadState,
} from "./gamepad";

/** A fake pad: `down` lists the buttons held; `axes` the stick. */
function pad(down: number[] = [], axes: number[] = [0, 0]): PadState {
  const pressed: boolean[] = [];
  for (const i of down) pressed[i] = true;
  return { pressed, axes };
}

const NONE = pad();

interface Fake {
  name: string;
  box: Box;
  text?: boolean;
  /** A combobox whose list is open. */
  open?: boolean;
}

/** A 2 x 2 grid: a (top left), b (top right), c (bottom left), d (bottom right, a text field). */
const grid: Fake[] = [
  { name: "a", box: { x: 0, y: 0, w: 100, h: 40 } },
  { name: "b", box: { x: 120, y: 0, w: 100, h: 40 } },
  { name: "c", box: { x: 0, y: 60, w: 100, h: 40 } },
  { name: "d", box: { x: 120, y: 60, w: 100, h: 40 }, text: true },
];

/** A column of four: v1 at the top, v4 at the bottom. */
const column: Fake[] = ["v1", "v2", "v3", "v4"].map((name, i) => ({
  name,
  box: { x: 0, y: i * 60, w: 100, h: 40 },
}));

function fakePage(items: Fake[]) {
  const calls: string[] = [];
  let focus: Fake | null = null;
  const actions: NavActions<Fake> = {
    targets: () => items.map((el) => ({ el, box: el.box })),
    focused: () => focus,
    focus: (el) => {
      focus = el;
      calls.push(`focus ${el.name}`);
    },
    activate: (el) => calls.push(`activate ${el.name}`),
    choosing: () => (focus?.open ? focus : null),
    key: (el, key) => calls.push(`key ${el.name} ${key}`),
    isTextField: (el) => el.text === true,
    textField: (el) => calls.push(`text ${el.name}`),
    keyboard: (el) => calls.push(`keyboard ${el.name}`),
    back: () => calls.push("back"),
    tabs: (step) => calls.push(`tabs ${step}`),
    settings: () => calls.push("settings"),
  };
  const nav = new PadNav<Fake>(() => actions);
  return { nav, calls, focused: () => focus?.name ?? null };
}

describe("nearestInDirection", () => {
  const boxes = grid.map((g) => g.box);

  test("moves to the box straight ahead", () => {
    expect(nearestInDirection(boxes[0]!, boxes, "right")).toBe(1);
    expect(nearestInDirection(boxes[0]!, boxes, "down")).toBe(2);
    expect(nearestInDirection(boxes[3]!, boxes, "left")).toBe(2);
    expect(nearestInDirection(boxes[3]!, boxes, "up")).toBe(1);
  });

  test("returns -1 at the edge of the screen", () => {
    expect(nearestInDirection(boxes[1]!, boxes, "right")).toBe(-1);
    expect(nearestInDirection(boxes[0]!, boxes, "up")).toBe(-1);
  });

  test("prefers a box straight ahead over a nearer one off to the side", () => {
    const from: Box = { x: 0, y: 0, w: 50, h: 50 };
    const candidates: Box[] = [
      // centre 60 across and 100 down: nearer in x than the other, but off to the side
      { x: 60, y: 100, w: 50, h: 50 },
      // centre 200 across and level: straight ahead
      { x: 200, y: 0, w: 50, h: 50 },
    ];
    expect(nearestInDirection(from, candidates, "right")).toBe(1);
  });
});

describe("padDirection", () => {
  test("reads the d-pad before the stick", () => {
    expect(padDirection(pad([PAD.left]))).toBe("left");
    expect(padDirection(pad([PAD.down], [0.9, 0]))).toBe("down");
  });

  test("reads the left stick past its threshold, on its larger axis", () => {
    expect(padDirection(pad([], [0.8, 0.1]))).toBe("right");
    expect(padDirection(pad([], [-0.2, -0.9]))).toBe("up");
    expect(padDirection(pad([], [0.3, 0.3]))).toBeNull();
  });
});

describe("padState", () => {
  test("reads a Gamepad's buttons and axes", () => {
    const gp = {
      buttons: [{ pressed: true, value: 1 }, { pressed: false, value: 0 }],
      axes: [0.5, -0.7],
    } as unknown as Gamepad;
    expect(padState(gp)).toEqual({ pressed: [true, false], axes: [0.5, -0.7] });
    expect(padDirection(padState(gp))).toBe("up");
  });
});

describe("PadNav focus and presses", () => {
  test("the first direction focuses the first thing on screen, then moves in the pad's direction", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.right]), 10);
    expect(page.focused()).toBe("a"); // nothing focused yet: the first thing gets it
    page.nav.step(NONE, 20);
    page.nav.step(pad([PAD.right]), 30);
    expect(page.focused()).toBe("b");
    page.nav.step(NONE, 40);
    page.nav.step(pad([PAD.down]), 50);
    expect(page.focused()).toBe("d");
  });

  test("a direction at the edge leaves the focus where it is", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.right]), 10); // a is focused
    page.nav.step(NONE, 20);
    page.nav.step(pad([PAD.up]), 30); // nothing above a
    expect(page.focused()).toBe("a");
  });

  test("a held direction repeats after the first delay, then at the repeat rate", () => {
    const page = fakePage(column);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.down]), 0); // nothing focused: v1
    expect(page.focused()).toBe("v1");
    page.nav.step(NONE, 5);
    page.nav.step(pad([PAD.down]), 10); // v2, and the hold starts
    expect(page.focused()).toBe("v2");
    page.nav.step(pad([PAD.down]), 300); // within the first delay: no move
    expect(page.focused()).toBe("v2");
    page.nav.step(pad([PAD.down]), 460); // the first repeat: v3
    expect(page.focused()).toBe("v3");
    page.nav.step(pad([PAD.down]), 500); // within the repeat rate: no move
    expect(page.focused()).toBe("v3");
    page.nav.step(pad([PAD.down]), 590); // v4
    expect(page.focused()).toBe("v4");
  });

  test("a held stick repeats on the clock, and a change of direction moves at once", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([], [-1, 0]), 0); // nothing focused: a
    expect(page.focused()).toBe("a");
    page.nav.step(pad([], [1, 0]), 100); // push right: a -> b
    expect(page.focused()).toBe("b");
    page.nav.step(pad([], [1, 0]), 300); // within the first delay: no move
    expect(page.focused()).toBe("b");
    page.nav.step(pad([], [1, 0]), 560); // past the first delay: nothing right of b, so it stays
    expect(page.focused()).toBe("b");
    page.nav.step(pad([], [-1, 0]), 700); // push left: b -> a at once
    expect(page.focused()).toBe("a");
  });

  test("A presses the focused thing; B, Start, LB and RB send their own actions", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.a]), 10); // nothing focused: A focuses the first thing
    expect(page.calls).toEqual(["focus a"]);
    page.nav.step(NONE, 20);
    page.nav.step(pad([PAD.a]), 30);
    expect(page.calls).toEqual(["focus a", "activate a"]);
    page.nav.step(NONE, 40);
    page.nav.step(pad([PAD.b]), 50);
    page.nav.step(NONE, 60);
    page.nav.step(pad([PAD.start]), 70);
    page.nav.step(NONE, 80);
    page.nav.step(pad([PAD.lb]), 90);
    page.nav.step(NONE, 100);
    page.nav.step(pad([PAD.rb]), 110);
    expect(page.calls).toEqual(["focus a", "activate a", "back", "settings", "tabs -1", "tabs 1"]);
  });

  test("a button held when the pad appears does nothing until it is pressed again", () => {
    const page = fakePage(grid);
    expect(page.nav.step(pad([PAD.a]), 0)).toBe(false);
    expect(page.calls).toEqual([]);
    page.nav.step(NONE, 10);
    page.nav.step(pad([PAD.a]), 20);
    expect(page.calls).toEqual(["focus a"]);
  });

  test("a disconnected pad forgets its held state", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.right]), 10); // a
    page.nav.step(null, 20);
    page.nav.step(NONE, 30);
    page.nav.step(pad([PAD.right]), 40); // a -> b, as on a fresh start
    expect(page.focused()).toBe("b");
  });

  test("a direction held when the pad appears moves nothing until it is released and pressed again", () => {
    const page = fakePage(grid);
    page.nav.step(pad([PAD.right]), 0); // held at connect: nothing
    expect(page.focused()).toBeNull();
    page.nav.step(pad([PAD.right]), 1000); // still held, long after: no repeat
    expect(page.focused()).toBeNull();
    page.nav.step(NONE, 1010);
    page.nav.step(pad([PAD.right]), 1020); // a fresh press: the first thing gets the focus
    expect(page.focused()).toBe("a");
  });
});

describe("PadNav with an open list", () => {
  // a is a button; sel is a combobox below it whose list is open.
  const list: Fake[] = [
    { name: "a", box: { x: 0, y: 0, w: 100, h: 40 } },
    { name: "sel", box: { x: 0, y: 60, w: 100, h: 40 }, open: true },
  ];

  test("the up and down directions, A and B go to the list as keys; left and right do nothing", () => {
    const page = fakePage(list);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.down]), 10); // nothing focused: a
    page.nav.step(NONE, 20);
    page.nav.step(pad([PAD.down]), 30); // a -> sel, the list is not open yet
    expect(page.focused()).toBe("sel");
    page.nav.step(NONE, 40);
    page.nav.step(pad([PAD.down]), 50); // the list is open: ArrowDown, no move
    page.nav.step(NONE, 60);
    page.nav.step(pad([PAD.up]), 70); // ArrowUp
    page.nav.step(NONE, 80);
    page.nav.step(pad([PAD.right]), 90); // nothing
    page.nav.step(NONE, 100);
    page.nav.step(pad([PAD.a]), 110); // Enter
    page.nav.step(NONE, 120);
    page.nav.step(pad([PAD.b]), 130); // Escape, not back
    expect(page.calls).toEqual([
      "focus a",
      "focus sel",
      "key sel ArrowDown",
      "key sel ArrowUp",
      "key sel Enter",
      "key sel Escape",
    ]);
  });
});

describe("isTextInput", () => {
  const input = (type: string, extra: { readOnly?: boolean; disabled?: boolean } = {}) => ({
    tag: "INPUT",
    type,
    readOnly: extra.readOnly === true,
    disabled: extra.disabled === true,
  });

  test("a text input, a search or a password input and a text area take typing", () => {
    expect(isTextInput(input("text"))).toBe(true);
    expect(isTextInput(input("search"))).toBe(true);
    expect(isTextInput(input("password"))).toBe(true);
    expect(isTextInput({ tag: "TEXTAREA", type: "textarea", readOnly: false, disabled: false })).toBe(true);
  });

  test("a read-only or disabled input does not (a Select's input is read-only)", () => {
    expect(isTextInput(input("text", { readOnly: true }))).toBe(false);
    expect(isTextInput(input("text", { disabled: true }))).toBe(false);
    expect(isTextInput({ tag: "TEXTAREA", type: "textarea", readOnly: true, disabled: false })).toBe(false);
  });

  test("buttons, checkboxes and other elements do not", () => {
    expect(isTextInput(input("checkbox"))).toBe(false);
    expect(isTextInput(input("radio"))).toBe(false);
    expect(isTextInput({ tag: "BUTTON", type: "", readOnly: false, disabled: false })).toBe(false);
  });
});

describe("PadNav text fields", () => {
  test("a text field the pad only moves over opens no keyboard", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.right]), 10); // a
    page.nav.step(NONE, 20);
    page.nav.step(pad([PAD.down]), 30); // a -> c, not a field
    page.nav.step(NONE, 40);
    page.nav.step(pad([PAD.right]), 50); // c -> d, a text field
    expect(page.calls).toEqual(["focus a", "focus c", "focus d"]);
  });

  test("Y on a text field opens the launcher's keyboard for it; Y elsewhere does nothing", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.right]), 10); // a
    page.nav.step(NONE, 20);
    page.nav.step(pad([PAD.y]), 30); // a is not a field
    expect(page.calls.filter((c) => c.startsWith("keyboard"))).toEqual([]);
    page.nav.step(NONE, 40);
    page.nav.step(pad([PAD.down]), 50); // a -> c
    page.nav.step(NONE, 60);
    page.nav.step(pad([PAD.right]), 70); // c -> d, the field
    page.nav.step(NONE, 80);
    page.nav.step(pad([PAD.y]), 90);
    expect(page.calls.at(-1)).toBe("keyboard d");
  });

  test("A on a text field asks for the keyboard", () => {
    const page = fakePage(grid);
    page.nav.step(NONE, 0);
    page.nav.step(pad([PAD.right]), 10); // a
    page.nav.step(NONE, 20);
    page.nav.step(pad([PAD.down]), 30); // c
    page.nav.step(NONE, 40);
    page.nav.step(pad([PAD.right]), 50); // d
    page.nav.step(NONE, 60);
    page.nav.step(pad([PAD.a]), 70);
    expect(page.calls.slice(-2)).toEqual(["activate d", "text d"]);
  });
});

describe("the focus ring", () => {
  test("is in the gate colour and only while the pad drives the page", () => {
    expect(GAMEPAD_CSS).toContain("html[data-gamepad] :focus");
    expect(GAMEPAD_CSS).toContain("--mantine-color-gate-6");
  });
});
