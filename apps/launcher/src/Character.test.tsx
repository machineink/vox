// The Character page rendered to markup: its three tabs across the top, the six places, the
// Wardrobe's outfit with its set, and the signed-out note.

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Catalogue, LookParts, Slot } from "./api";
import { Character, CharacterEditor, INVENTORY_TAB, readLooks, wearablesOf, wornOf, type Tab } from "./Character";
import { packId } from "./dress";
import { theme } from "./theme";

const cat: Catalogue = {
  characters: [
    { model: "models/blue.glb", name: "Blue", group: "Main", portrait: "portraits/blue.png" },
    { model: "models/cat.glb", name: "Cat", group: "Animals", portrait: "portraits/cat.png", family: "cat", family_name: "Cat", outfit: "Classic", coat: "Classic" },
    { model: "models/cat_chef.glb", name: "Orange tabby cat", group: "Animals", portrait: "portraits/cat_chef.png", family: "cat", family_name: "Cat", outfit: "Orange tabby", coat: "Orange tabby" },
  ],
  wardrobe: [
    { id: "crown", slot: "hat", label: "a crown", file: "props/wardrobe/crown.glb" },
    { id: "glasses", slot: "face", label: "some glasses", file: "props/wardrobe/glasses.glb" },
    {
      id: "outfit_chef",
      slot: "body",
      label: "chef's whites",
      file: "props/outfits/chef/standard.glb",
      files: { standard: "props/outfits/chef/standard.glb", wide: "props/outfits/chef/wide.glb", peanut: "props/outfits/chef/peanut.glb" },
      set: ["chef_hat"],
    },
    { id: "chef_hat", slot: "hat", label: "a chef's toque", file: "props/outfits/chef/hat.glb" },
  ],
};
const hash = "a".repeat(64);
const parts: LookParts[] = [
  { hash, id: "vox-christmas", name: "Christmas", items: [{ id: "scarf", label: "a scarf", slot: "neck" }], characters: [{ id: "elf", label: "Elf" }], emotes: [{ id: "jingle", label: "Jingle" }] },
];

const noop = () => {};

function wrap(node: ReactNode) {
  return renderToStaticMarkup(<MantineProvider theme={theme} forceColorScheme="dark">{node}</MantineProvider>);
}

function editor(tab: Tab, slot: Slot = "body", wear: Record<string, string> = { body: "outfit_chef" }, hasCharacter = true, showInventory = true) {
  return wrap(
    <CharacterEditor
      catalogue={cat}
      parts={parts}
      pick={{ model: "models/cat_chef.glb", wear }}
      onPick={noop}
      tab={tab}
      onTab={noop}
      slot={slot}
      onSlot={noop}
      hasCharacter={hasCharacter}
      dirty={false}
      saving={false}
      status={null}
      alsoStream={false}
      onAlsoStream={noop}
      looks={[]}
      onLooks={noop}
      onSave={noop}
      onUndo={noop}
      inventory={<p>the loadout</p>}
      showInventory={showInventory}
    />,
  );
}

describe("the Character page", () => {
  test("signed out, it asks to sign in", () => {
    const html = wrap(<Character signedIn={false} locked={false} onSignIn={noop} active onError={noop} />);
    expect(html).toContain("Sign in to make your character");
  });

  test("has Who, Wardrobe and Inventory as tabs across the top", () => {
    const html = editor("wardrobe");
    for (const t of ["Who", "Wardrobe", "Inventory"]) expect(html).toMatch(new RegExp(`role="tab"[^>]*>(?:(?!</button>).)*${t}`));
    expect(html).toContain("Save character");
    expect(html).toMatch(/<button[^>]*disabled[^>]*>(?:(?!<\/button>).)*Save character/);
    expect(html).toContain("Also use this character in Stream");
  });

  test("the preview lists all six places, an outfit among them", () => {
    const html = editor("wardrobe");
    for (const p of ["Outfit", "Head", "Face", "Neck", "Back", "Hand"]) expect(html).toContain(`>${p}<`);
    expect(html).toContain("chef&#x27;s whites");
    expect(html).toContain("Take off chef&#x27;s whites");
  });

  test("the Wardrobe offers an outfit's set, and the collections' things beside the game's own", () => {
    const html = editor("wardrobe");
    expect(html).toContain("comes with chef&#x27;s toque");
    expect(html).toContain("Wear the set");
    expect(editor("wardrobe", "neck")).toContain("scarf");
    expect(editor("wardrobe", "neck")).toContain("Christmas");
    expect(html).toContain("Jingle (Christmas)");
  });

  test("Who shows the cat family once, by coat, and the collections' characters", () => {
    const html = editor("who");
    expect(html).toContain("Cat, 2 coats");
    expect(html).toContain("Cat: coat");
    expect(html).toContain("Orange tabby");
    expect(html).toContain("Elf (Christmas)");
  });

  test("with the Inventory tab switched off there is no tab and no loadout, even if asked for", () => {
    expect(INVENTORY_TAB).toBe(true);
    const off = wrap(
      <CharacterEditor
        catalogue={cat}
        parts={parts}
        pick={{ model: "models/cat_chef.glb", wear: {} }}
        onPick={noop}
        tab="inventory"
        onTab={noop}
        slot="body"
        onSlot={noop}
        hasCharacter
        dirty={false}
        saving={false}
        status={null}
        alsoStream={false}
        onAlsoStream={noop}
        looks={[]}
        onLooks={noop}
        onSave={noop}
        onUndo={noop}
        inventory={<p>the loadout</p>}
        showInventory={false}
      />,
    );
    expect(off).not.toMatch(/role="tab"[^>]*>(?:(?!<\/button>).)*Inventory/);
    expect(off).not.toContain("the loadout");
  });

  test("Inventory shows the loadout in place of the columns", () => {
    const html = editor("inventory");
    expect(html).toContain("the loadout");
    expect(html).not.toContain("What you wear");
  });

  test("a first character is made with Create character", () => {
    expect(editor("who", "body", {}, false)).toContain("Create character");
  });

  test("the turntable gets what is worn in place order, an outfit with its per-shape files", () => {
    const worn = wornOf({ model: "models/blue.glb", wear: { face: "glasses", hat: "crown", body: "outfit_chef" } }, cat);
    expect(worn.map((w) => w.slot)).toEqual(["body", "hat", "face"]);
    expect(worn[0]?.files?.wide).toBe("props/outfits/chef/wide.glb");
    expect(wornOf({ model: "models/blue.glb", wear: { hat: "gone" } }, cat)).toEqual([]);
  });

  test("a collection's character is named by its label, not its id", () => {
    const html = wrap(
      <CharacterEditor
        catalogue={cat}
        parts={parts}
        pick={{ model: packId("vox-christmas", "elf", hash), wear: {} }}
        onPick={noop}
        tab="wardrobe"
        onTab={noop}
        slot="body"
        onSlot={noop}
        hasCharacter
        dirty={false}
        saving={false}
        status={null}
        alsoStream={false}
        onAlsoStream={noop}
        looks={[]}
        onLooks={noop}
        onSave={noop}
        onUndo={noop}
      />,
    );
    expect(html).toContain(">Elf<");
    expect(html).not.toContain("vox-christmas:elf");
  });

  test("saved looks with a wrong shape are dropped on read", () => {
    const good = { name: "Snow", pick: { model: "models/blue.glb", wear: { hat: "crown" }, kept: [`vox-christmas:elf@${hash}`] } };
    const bad = [
      { name: "wear is a string", pick: { model: "models/blue.glb", wear: "crown" } },
      { name: "wear is null", pick: { model: "models/blue.glb", wear: null } },
      { name: "a slot is a number", pick: { model: "models/blue.glb", wear: { hat: 3 } } },
      { name: "kept is not a list", pick: { model: "models/blue.glb", wear: {}, kept: "x" } },
      { name: "kept has a number", pick: { model: "models/blue.glb", wear: {}, kept: [1] } },
    ];
    const store = new Map<string, string>([["vox.character.looks", JSON.stringify([good, ...bad])]]);
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) },
    });
    try {
      expect(readLooks().map((l) => l.name)).toEqual(["Snow"]);
    } finally {
      Reflect.deleteProperty(globalThis, "localStorage");
    }
  });

  test("wearables are the game's own first, then the collections' by pack id", () => {
    const all = wearablesOf(cat, parts);
    expect(all[0]?.from).toBeNull();
    expect(all.at(-1)?.id).toBe(`vox-christmas:scarf@${hash}`);
  });
});
