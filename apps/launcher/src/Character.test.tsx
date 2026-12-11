// The Character tab rendered to markup: the editor for an account with a character, the wizard for
// one without, and the signed-out note.

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Catalogue } from "./api";
import { Character, CharacterEditor, wornOf } from "./Character";
import type { Step } from "./cast";
import { theme } from "./theme";

const cat: Catalogue = {
  characters: [
    { model: "models/blue.glb", name: "Blue", group: "Main", portrait: "portraits/blue.png" },
    { model: "models/cat.glb", name: "Cat", group: "Animals", portrait: "portraits/cat.png", family: "cat", family_name: "Cat", outfit: "Plain" },
    { model: "models/cat_chef.glb", name: "Cat chef", group: "Animals", portrait: "portraits/cat_chef.png", family: "cat", family_name: "Cat", outfit: "Chef" },
  ],
  wardrobe: [
    { id: "crown", slot: "hat", label: "a crown", file: "props/wardrobe/crown.glb" },
    { id: "glasses", slot: "face", label: "some glasses", file: "props/wardrobe/glasses.glb" },
  ],
};

const noop = () => {};

function wrap(node: ReactNode) {
  return renderToStaticMarkup(<MantineProvider theme={theme} forceColorScheme="dark">{node}</MantineProvider>);
}

function editor(mode: "edit" | "wizard", step: Step, model = "models/cat.glb", hasCharacter = true) {
  return wrap(
    <CharacterEditor
      catalogue={cat}
      pick={{ model, wear: { hat: "crown" } }}
      onPick={noop}
      mode={mode}
      step={step}
      onStep={noop}
      hasCharacter={hasCharacter}
      dirty={false}
      saving={false}
      status={null}
      alsoAvatar={false}
      onAlsoAvatar={noop}
      onSave={noop}
      onSwitch={noop}
    />,
  );
}

describe("the Character tab", () => {
  test("signed out, it asks to sign in", () => {
    const html = wrap(<Character signedIn={false} locked={false} onSignIn={noop} active onError={noop} />);
    expect(html).toContain("Sign in to make your character");
  });

  test("editing shows the groups, the outfits, every slot with Nothing, and a Save that waits for a change", () => {
    const html = editor("edit", "who");
    expect(html).toContain("Your character");
    expect(html).toContain("Vox&#x27;s own");
    expect(html).toContain("Animals");
    expect(html).toContain("Cat, 2 outfits");
    expect(html).toContain("Chef");
    expect(html).toContain("On your head");
    expect(html).toContain("On your face");
    expect(html).toContain("In your hand");
    expect(html.match(/Nothing/g)?.length).toBe(3);
    expect(html).toContain("New character");
    expect(html).toContain("Save character");
    expect(html).toMatch(/<button[^>]*disabled[^>]*>(?:(?!<\/button>).)*Save character/);
    expect(html).toContain("Also use this character in Vox Avatar");
  });

  test("the wizard goes one step at a time, and the outfit step only for a character with outfits", () => {
    const who = editor("wizard", "who", "models/blue.glb", false);
    expect(who).toContain("Make your character");
    expect(who).toContain("Step 1 of 3: Pick someone to be");
    expect(who).not.toContain("On your head</h3>");
    expect(who).not.toContain("Cancel");

    const outfit = editor("wizard", "outfit");
    expect(outfit).toContain("Step 2 of 4: Pick an outfit");
    expect(outfit).toContain("Chef");

    const wear = editor("wizard", "wear", "models/blue.glb");
    expect(wear).toContain("Step 2 of 3: Pick something to wear");
    expect(wear).toContain("On your head");
    expect(wear).toContain("Cancel");
  });

  test("the last step reviews, and saving a first character is Create character", () => {
    const html = editor("wizard", "review", "models/blue.glb", false);
    expect(html).toContain("Create character");
    expect(html).toContain("hat: crown");
    expect(html).toContain("Back");
    expect(html).not.toContain(">Next<");
    expect(editor("wizard", "review", "models/blue.glb", true)).toContain("Save new character");
  });

  test("the 3D view is mounted for the pick, and what is worn goes to it in slot order", () => {
    const html = editor("edit", "who");
    // the turntable's box, with its canvas, is there; the portrait fallback only after a failure
    expect(html).toContain("Your character, turning");
    expect(html).toContain("<canvas");
    const pick = { model: "models/blue.glb", wear: { face: "glasses", hat: "crown" } };
    expect(wornOf(pick, cat)).toEqual([
      { slot: "hat", id: "crown", file: "props/wardrobe/crown.glb" },
      { slot: "face", id: "glasses", file: "props/wardrobe/glasses.glb" },
    ]);
    expect(wornOf({ model: "models/blue.glb", wear: { hat: "gone" } }, cat)).toEqual([]);
  });
});
