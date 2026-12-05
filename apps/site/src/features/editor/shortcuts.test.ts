// Tests for the editor's keyboard shortcuts: which key means which action, and when a key is left
// alone (while typing, with Alt held, or with a dialog open).

import { describe, expect, test } from "bun:test";
import { shortcutFor, targetOf, type ShortcutEvent } from "./shortcuts";

const plain: ShortcutEvent = {
  key: "a",
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  repeat: false,
  target: { tagName: "CANVAS", isContentEditable: false, role: "" },
  modalOpen: false,
};

/** the plain event with some fields changed */
function press(over: Partial<ShortcutEvent>): ShortcutEvent {
  return { ...plain, ...over };
}

describe("shortcutFor fires", () => {
  test("Ctrl+Z is undo, Ctrl+Shift+Z and Ctrl+Y are redo", () => {
    expect(shortcutFor(press({ key: "z", ctrlKey: true }))).toBe("undo");
    expect(shortcutFor(press({ key: "Z", ctrlKey: true, shiftKey: true }))).toBe("redo");
    expect(shortcutFor(press({ key: "y", ctrlKey: true }))).toBe("redo");
  });

  test("Delete and Backspace remove the selection, Escape deselects", () => {
    expect(shortcutFor(press({ key: "Delete" }))).toBe("remove");
    expect(shortcutFor(press({ key: "Backspace" }))).toBe("remove");
    expect(shortcutFor(press({ key: "Escape" }))).toBe("deselect");
  });

  test("Ctrl+C copies, Ctrl+V picks the Paste tool", () => {
    expect(shortcutFor(press({ key: "c", ctrlKey: true }))).toBe("copy");
    expect(shortcutFor(press({ key: "C", ctrlKey: true }))).toBe("copy");
    expect(shortcutFor(press({ key: "v", ctrlKey: true }))).toBe("paste");
    expect(shortcutFor(press({ key: "V", ctrlKey: true }))).toBe("paste");
  });

  test("a plain R turns the Paste tool and a plain M mirrors it", () => {
    expect(shortcutFor(press({ key: "r" }))).toBe("turn");
    expect(shortcutFor(press({ key: "R" }))).toBe("turn");
    expect(shortcutFor(press({ key: "m" }))).toBe("mirror");
    expect(shortcutFor(press({ key: "M" }))).toBe("mirror");
  });

  test("the Meta key (Cmd on a Mac) does the same as Ctrl", () => {
    expect(shortcutFor(press({ key: "z", metaKey: true }))).toBe("undo");
    expect(shortcutFor(press({ key: "Z", metaKey: true, shiftKey: true }))).toBe("redo");
  });

  test("the key arrives in either case", () => {
    expect(shortcutFor(press({ key: "Z", ctrlKey: true }))).toBe("undo");
    expect(shortcutFor(press({ key: "Y", ctrlKey: true }))).toBe("redo");
  });

  test("a held key does not repeat undo, redo or remove", () => {
    expect(shortcutFor(press({ key: "z", ctrlKey: true, repeat: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Z", ctrlKey: true, shiftKey: true, repeat: true }))).toBeNull();
    expect(shortcutFor(press({ key: "y", ctrlKey: true, repeat: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Delete", repeat: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Backspace", repeat: true }))).toBeNull();
  });

  test("a held key does not repeat copy, paste, turn or mirror", () => {
    expect(shortcutFor(press({ key: "c", ctrlKey: true, repeat: true }))).toBeNull();
    expect(shortcutFor(press({ key: "v", ctrlKey: true, repeat: true }))).toBeNull();
    expect(shortcutFor(press({ key: "r", repeat: true }))).toBeNull();
    expect(shortcutFor(press({ key: "m", repeat: true }))).toBeNull();
  });

  test("Escape still deselects when it repeats", () => {
    expect(shortcutFor(press({ key: "Escape", repeat: true }))).toBe("deselect");
  });
});

describe("shortcutFor leaves a key alone", () => {
  test("while typing in an input, a textarea, a select or editable text", () => {
    for (const tagName of ["INPUT", "TEXTAREA", "SELECT"]) {
      const target = { tagName, isContentEditable: false, role: "" };
      expect(shortcutFor(press({ key: "z", ctrlKey: true, target }))).toBeNull();
      expect(shortcutFor(press({ key: "Delete", target }))).toBeNull();
      expect(shortcutFor(press({ key: "Escape", target }))).toBeNull();
    }
    const editable = { tagName: "DIV", isContentEditable: true, role: "" };
    expect(shortcutFor(press({ key: "Backspace", target: editable }))).toBeNull();
    // copying and pasting text in a field is the field's own; so are plain R and M
    for (const key of ["c", "v"]) {
      expect(shortcutFor(press({ key, ctrlKey: true, target: editable }))).toBeNull();
    }
    for (const key of ["r", "m"]) {
      expect(shortcutFor(press({ key, target: editable }))).toBeNull();
    }
  });

  test("while typing in an element with a textbox or searchbox role", () => {
    for (const role of ["textbox", "searchbox"]) {
      const target = { tagName: "DIV", isContentEditable: false, role };
      expect(shortcutFor(press({ key: "z", ctrlKey: true, target }))).toBeNull();
      expect(shortcutFor(press({ key: "Delete", target }))).toBeNull();
      expect(shortcutFor(press({ key: "Escape", target }))).toBeNull();
    }
  });

  test("not on an element with another role", () => {
    const target = { tagName: "DIV", isContentEditable: false, role: "button" };
    expect(shortcutFor(press({ key: "Delete", target }))).toBe("remove");
  });

  test("with Alt held", () => {
    expect(shortcutFor(press({ key: "c", ctrlKey: true, altKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "v", ctrlKey: true, altKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "r", altKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "m", altKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "z", ctrlKey: true, altKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Delete", altKey: true }))).toBeNull();
  });

  test("while a dialog or confirm is open", () => {
    expect(shortcutFor(press({ key: "z", ctrlKey: true, modalOpen: true }))).toBeNull();
    expect(shortcutFor(press({ key: "c", ctrlKey: true, modalOpen: true }))).toBeNull();
    expect(shortcutFor(press({ key: "r", modalOpen: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Escape", modalOpen: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Delete", modalOpen: true }))).toBeNull();
  });

  test("unknown keys, and keys with the wrong modifiers", () => {
    expect(shortcutFor(press({ key: "a" }))).toBeNull();
    expect(shortcutFor(press({ key: "Enter" }))).toBeNull();
    expect(shortcutFor(press({ key: "z" }))).toBeNull();
    expect(shortcutFor(press({ key: "y" }))).toBeNull();
    expect(shortcutFor(press({ key: "y", ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Delete", ctrlKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "Escape", shiftKey: true }))).toBeNull();
    // with Shift, R and M are not the Paste tool's keys
    expect(shortcutFor(press({ key: "R", shiftKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "M", shiftKey: true }))).toBeNull();
    // Ctrl+Shift+C (inspect) and Ctrl+Shift+V (paste as plain text) are the browser's
    expect(shortcutFor(press({ key: "c", ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "C", ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "v", ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "V", metaKey: true, shiftKey: true }))).toBeNull();
  });

  test("plain C and V (without Ctrl or Cmd) do nothing", () => {
    expect(shortcutFor(press({ key: "c" }))).toBeNull();
    expect(shortcutFor(press({ key: "v" }))).toBeNull();
  });

  test("Ctrl+R and Ctrl+M are left to the browser", () => {
    expect(shortcutFor(press({ key: "r", ctrlKey: true }))).toBeNull();
    expect(shortcutFor(press({ key: "m", metaKey: true }))).toBeNull();
  });
});

describe("targetOf", () => {
  test("reads the tag, editable flag and role of an element", () => {
    expect(targetOf({ tagName: "INPUT", isContentEditable: false, getAttribute: () => null })).toEqual({
      tagName: "INPUT",
      isContentEditable: false,
      role: "",
    });
    expect(targetOf({ tagName: "DIV", isContentEditable: true })).toEqual({
      tagName: "DIV",
      isContentEditable: true,
      role: "",
    });
  });

  test("reads the first token of the role attribute, lower-cased", () => {
    const element = (role: string) => ({
      tagName: "DIV",
      isContentEditable: false,
      getAttribute: (name: string) => (name === "role" ? role : null),
    });
    expect(targetOf(element("textbox"))?.role).toBe("textbox");
    expect(targetOf(element("  SearchBox  button "))?.role).toBe("searchbox");
    expect(targetOf(element(""))?.role).toBe("");
  });

  test("is null for anything else (the window, a text node, nothing)", () => {
    expect(targetOf(null)).toBeNull();
    expect(targetOf({})).toEqual({ tagName: "", isContentEditable: false, role: "" });
  });
});
