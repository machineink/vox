// The prototype's fake data (docs/design/wearable-outfits.md). Nothing here is read by the real
// launcher. Characters carry a body shape (measured in the design doc's survey: standard, wide,
// peanut); outfits are colours by region plus details placed in fractions of the part they sit
// on, so the same outfit fits every shape. The real build fits voxel parts per shape instead.

export type Shape = "standard" | "wide" | "peanut";
export type Species = "dog" | "cat" | "human" | "capybara" | "rhino" | "peanut" | "donkey";
export type Slot = "body" | "hat" | "face" | "hand" | "back" | "neck";

export const SLOTS: { slot: Slot; name: string; hint: string }[] = [
  { slot: "body", name: "Outfit", hint: "Clothes on the body, arms and legs" },
  { slot: "hat", name: "Head", hint: "Hats and helmets" },
  { slot: "face", name: "Face", hint: "Glasses, masks, patches" },
  { slot: "neck", name: "Neck", hint: "Scarves, ties, collars" },
  { slot: "back", name: "Back", hint: "Capes and packs" },
  { slot: "hand", name: "Hand", hint: "Something to hold" },
];

export interface Being {
  id: string;
  name: string;
  group: "Main" | "Cast" | "Animals";
  species: Species;
  shape: Shape;
  /** fur or skin */
  skin: string;
  /** muzzle, chest or hair */
  accent: string;
  /** a family (the cats' coats): the picker shows the family once */
  family?: string;
  coat?: string;
}

const cat = (id: string, coat: string, skin: string, accent: string): Being => ({
  id: `cat_${id}`,
  name: `${coat} cat`,
  group: "Animals",
  species: "cat",
  shape: "standard",
  skin,
  accent,
  family: "Cat",
  coat,
});

export const BEINGS: Being[] = [
  { id: "blue", name: "Blue", group: "Main", species: "dog", shape: "standard", skin: "#7f8a9c", accent: "#f2f2ee" },
  { id: "senator", name: "Senator", group: "Cast", species: "human", shape: "standard", skin: "#e0b48e", accent: "#8a8f99" },
  { id: "reporter", name: "Reporter", group: "Cast", species: "human", shape: "standard", skin: "#b07b58", accent: "#2b1c14" },
  { id: "staffer", name: "Staffer", group: "Cast", species: "human", shape: "standard", skin: "#f0c8a4", accent: "#c9893a" },
  { id: "officer", name: "Officer", group: "Cast", species: "human", shape: "wide", skin: "#8c5a3c", accent: "#1d1a1c" },
  { id: "dog", name: "Dog", group: "Animals", species: "dog", shape: "standard", skin: "#c48a4a", accent: "#f4e2c4" },
  { id: "donkey", name: "Donkey", group: "Animals", species: "donkey", shape: "standard", skin: "#8b8580", accent: "#e8e2d8" },
  { id: "capybara", name: "Yuzu the capybara", group: "Animals", species: "capybara", shape: "wide", skin: "#a8744a", accent: "#7a5232" },
  { id: "rhino", name: "Rhino", group: "Animals", species: "rhino", shape: "wide", skin: "#9a9aa2", accent: "#c4c4ca" },
  { id: "peanut", name: "Peanut", group: "Animals", species: "peanut", shape: "peanut", skin: "#d9a865", accent: "#b9864a" },
  cat("grey_tabby", "Grey tabby", "#9696a0", "#f4f2ec"),
  cat("orange_tabby", "Orange tabby", "#e28c3c", "#f8e8cc"),
  cat("black", "Black", "#28262e", "#38363e"),
  cat("white", "White", "#f6f4f0", "#ffffff"),
  cat("calico", "Calico", "#f6f2ea", "#de8438"),
  cat("tuxedo", "Tuxedo", "#222026", "#f6f4ee"),
  cat("lilac", "Lilac", "#c4b6c0", "#d4c8d0"),
  cat("sphynx", "Sphynx", "#e8b4a8", "#f0c4b8"),
];

/** A detail on a part, in fractions of that part's box: x0, y0, x1, y1 from its bottom-left. */
export type Detail = [part: "torso" | "legs", x0: number, y0: number, x1: number, y1: number, colour: string];

export interface Outfit {
  torso: string;
  /** sleeves: upper arm, and the lower arm for long sleeves */
  upper?: string;
  lower?: string;
  /** trousers: upper leg, and the lower leg unless shorts */
  thigh?: string;
  shin?: string;
  shoes?: string;
  gloves?: string;
  details?: Detail[];
  /** a skirt or tutu over the hips, in voxels past the torso on each side */
  skirt?: [colour: string, flare: number];
}

export type Source = { kind: "vox" } | { kind: "collection"; name: string } | { kind: "earned"; how: string };

export interface Wearable {
  id: string;
  name: string;
  slot: Slot;
  source: Source;
  /** you have it; when false the item can be tried on but not saved */
  owned: boolean;
  /** body items: the outfit; other slots: the drawing's own colours */
  outfit?: Outfit;
  colour?: string;
  colour2?: string;
  /** the shape the drawing uses */
  look?: string;
  /** the other pieces of the same set (the cat outfits came with a hat) */
  set?: string[];
  isNew?: boolean;
}

const vox: Source = { kind: "vox" };
const W = "#f6f6f2";
const K = "#26242a";

export const WEARABLES: Wearable[] = [
  // ---- outfits (body), split out of the 24 cats
  { id: "chef", name: "Chef's whites", slot: "body", source: vox, owned: true, set: ["toque", "neckerchief_red"],
    outfit: { torso: W, upper: W, lower: W, thigh: "#ececec", shin: "#ececec", shoes: K, details: [["torso", 0.25, 0.3, 0.35, 0.36, "#bebec4"], ["torso", 0.65, 0.3, 0.75, 0.36, "#bebec4"], ["torso", 0.25, 0.55, 0.35, 0.61, "#bebec4"], ["torso", 0.65, 0.55, 0.75, 0.61, "#bebec4"]] } },
  { id: "wizard", name: "Wizard's robe", slot: "body", source: vox, owned: true, set: ["wizard_hat"],
    outfit: { torso: "#5b2f8f", upper: "#5b2f8f", lower: "#5b2f8f", thigh: "#5b2f8f", shin: "#5b2f8f", shoes: "#3a1f5c", skirt: ["#5b2f8f", 1.5], details: [["torso", 0.2, 0.6, 0.28, 0.68, "#f2d64a"], ["torso", 0.68, 0.3, 0.76, 0.38, "#f2d64a"], ["torso", 0.45, 0.1, 0.53, 0.18, "#f2d64a"]] } },
  { id: "astronaut", name: "Spacesuit", slot: "body", source: vox, owned: true, set: ["bubble_helmet", "backpack"],
    outfit: { torso: "#f2f2f2", upper: "#f2f2f2", lower: "#f2f2f2", thigh: "#f2f2f2", shin: "#f2f2f2", shoes: "#cfd3da", gloves: "#cfd3da", details: [["torso", 0.3, 0.5, 0.7, 0.75, "#6a7a90"], ["torso", 0.38, 0.58, 0.46, 0.66, "#e85a3a"]] } },
  { id: "pirate", name: "Pirate's garb", slot: "body", source: vox, owned: true, set: ["bandana", "eyepatch"],
    outfit: { torso: "#f0f0ee", upper: "#f0f0ee", thigh: "#2c2a30", shin: "#2c2a30", shoes: K, details: [["torso", 0, 0.2, 1, 0.3, "#2c4a8a"], ["torso", 0, 0.45, 1, 0.55, "#2c4a8a"], ["torso", 0, 0.7, 1, 0.8, "#2c4a8a"], ["torso", 0, 0.0, 1, 0.12, "#e0b030"]] } },
  { id: "knight", name: "Knight's armour", slot: "body", source: vox, owned: false, set: ["helm"],
    outfit: { torso: "#2c58a8", upper: "#b8bec8", lower: "#b8bec8", thigh: "#b8bec8", shin: "#b8bec8", shoes: "#8a909a", gloves: "#8a909a", details: [["torso", 0.44, 0.15, 0.56, 0.85, "#e8c040"], ["torso", 0.25, 0.55, 0.75, 0.65, "#e8c040"]] } },
  { id: "detective", name: "Trench coat", slot: "body", source: vox, owned: true, set: ["deerstalker"],
    outfit: { torso: "#c49a5c", upper: "#c49a5c", lower: "#c49a5c", thigh: "#4a4038", shin: "#4a4038", shoes: "#3a2a20", skirt: ["#c49a5c", 0.5], details: [["torso", 0, 0.28, 1, 0.36, "#7a5a30"], ["torso", 0.46, 0.36, 0.54, 1, "#a8804a"]] } },
  { id: "sailor", name: "Sailor suit", slot: "body", source: vox, owned: true, set: ["sailor_cap", "neckerchief_red"],
    outfit: { torso: W, upper: W, lower: W, thigh: "#24306a", shin: "#24306a", shoes: K, details: [["torso", 0, 0.75, 1, 1, "#24306a"], ["torso", 0.38, 0.55, 0.62, 0.75, "#24306a"]] } },
  { id: "firefighter", name: "Turnout gear", slot: "body", source: vox, owned: true, set: ["fire_helmet"],
    outfit: { torso: "#c8a868", upper: "#c8a868", lower: "#c8a868", thigh: "#c8a868", shin: "#c8a868", shoes: K, gloves: K, details: [["torso", 0, 0.3, 1, 0.38, "#e8f060"], ["torso", 0, 0.62, 1, 0.7, "#e8f060"], ["legs", 0, 0.25, 1, 0.33, "#e8f060"]] } },
  { id: "barista", name: "Barista's apron", slot: "body", source: vox, owned: true, set: ["beanie"],
    outfit: { torso: "#24222a", upper: "#24222a", thigh: "#3a4a6a", shin: "#3a4a6a", shoes: "#5a3a2a", details: [["torso", 0.15, 0, 0.85, 0.8, "#7a5032"], ["torso", 0.6, 0.55, 0.78, 0.65, W]] } },
  { id: "rockstar", name: "Leather jacket", slot: "body", source: vox, owned: true, set: ["shades"],
    outfit: { torso: "#1c1a20", upper: "#1c1a20", lower: "#1c1a20", thigh: "#3c5a8c", shin: "#3c5a8c", shoes: K, details: [["torso", 0.35, 0, 0.65, 1, "#c8303a"], ["torso", 0.1, 0.8, 0.2, 0.86, "#c4c8d0"], ["torso", 0.8, 0.8, 0.9, 0.86, "#c4c8d0"]] } },
  { id: "ballerina", name: "Tutu", slot: "body", source: vox, owned: true, set: ["tiara"],
    outfit: { torso: "#f4a8c0", shoes: "#f4a8c0", skirt: ["#f8c4d4", 3] } },
  { id: "hero", name: "Super suit", slot: "body", source: vox, owned: true, set: ["cape_red", "domino"],
    outfit: { torso: "#2a58c8", upper: "#2a58c8", lower: "#2a58c8", thigh: "#2a58c8", shin: "#2a58c8", shoes: "#d0302a", gloves: "#d0302a", details: [["torso", 0.36, 0.5, 0.64, 0.75, "#f0c43a"]] } },
  { id: "gardener", name: "Overalls", slot: "body", source: vox, owned: true, set: ["sun_hat"],
    outfit: { torso: "#4a9a4a", upper: "#4a9a4a", thigh: "#4a6aa8", shin: "#4a6aa8", shoes: "#3a8a3a", details: [["torso", 0.2, 0, 0.8, 0.65, "#4a6aa8"], ["torso", 0.2, 0.65, 0.3, 1, "#4a6aa8"], ["torso", 0.7, 0.65, 0.8, 1, "#4a6aa8"]] } },
  { id: "office", name: "Shirt and tie", slot: "body", source: vox, owned: true, set: ["glasses"],
    outfit: { torso: W, upper: W, lower: W, thigh: "#6a6c74", shin: "#6a6c74", shoes: K, details: [["torso", 0.44, 0.2, 0.56, 0.95, "#2a4a9a"], ["torso", 0.7, 0.4, 0.8, 0.5, "#c84040"]] } },
  { id: "pajamas", name: "Pyjamas", slot: "body", source: vox, owned: true, set: ["nightcap"],
    outfit: { torso: "#8ab4e8", upper: "#8ab4e8", lower: "#8ab4e8", thigh: "#8ab4e8", shin: "#8ab4e8", shoes: "#7a4a9a", details: [["torso", 0.2, 0, 0.3, 1, "#3a64a8"], ["torso", 0.5, 0, 0.6, 1, "#3a64a8"], ["torso", 0.8, 0, 0.9, 1, "#3a64a8"]] } },
  { id: "sweater", name: "Cosy jumper", slot: "body", source: vox, owned: true,
    outfit: { torso: "#c43a3a", upper: "#c43a3a", lower: "#c43a3a", shoes: "#f0e6d4", details: [["torso", 0.2, 0, 0.3, 0.9, "#a82a2a"], ["torso", 0.7, 0, 0.8, 0.9, "#a82a2a"], ["torso", 0.1, 0.88, 0.9, 1, "#a82a2a"]] } },
  { id: "elf_suit", name: "Elf's tunic", slot: "body", source: { kind: "collection", name: "Christmas" }, owned: true, isNew: true, set: ["elf_hat"],
    outfit: { torso: "#2a8a4a", upper: "#2a8a4a", lower: "#2a8a4a", thigh: "#c83a3a", shin: "#c83a3a", shoes: "#2a8a4a", skirt: ["#2a8a4a", 1], details: [["torso", 0, 0.3, 1, 0.4, K], ["torso", 0.42, 0.3, 0.58, 0.4, "#e8c040"]] } },
  { id: "royal_robe", name: "Royal robe", slot: "body", source: { kind: "earned", how: "Lead three raids your party wins" }, owned: false, set: ["crown", "cape_ermine"],
    outfit: { torso: "#a82a3a", upper: "#a82a3a", lower: "#a82a3a", thigh: "#7a1a2a", shin: "#7a1a2a", shoes: "#e0b030", details: [["torso", 0, 0.85, 1, 1, W], ["torso", 0.46, 0, 0.54, 0.85, "#e0b030"]] } },

  // ---- head
  { id: "toque", name: "Chef's toque", slot: "hat", source: vox, owned: true, look: "toque", colour: W },
  { id: "wizard_hat", name: "Wizard hat", slot: "hat", source: vox, owned: true, look: "cone", colour: "#5b2f8f", colour2: "#f2d64a" },
  { id: "bubble_helmet", name: "Bubble helmet", slot: "hat", source: vox, owned: true, look: "bubble", colour: "#bfe4ff" },
  { id: "bandana", name: "Red bandana", slot: "hat", source: vox, owned: true, look: "band", colour: "#c8303a" },
  { id: "helm", name: "Open helm", slot: "hat", source: vox, owned: false, look: "helm", colour: "#b8bec8", colour2: "#d0302a" },
  { id: "deerstalker", name: "Deerstalker", slot: "hat", source: vox, owned: true, look: "cap", colour: "#8a6a4a" },
  { id: "sailor_cap", name: "Sailor's cap", slot: "hat", source: vox, owned: true, look: "cap", colour: W },
  { id: "fire_helmet", name: "Fire helmet", slot: "hat", source: vox, owned: true, look: "helm", colour: "#d0302a", colour2: "#e8c040" },
  { id: "beanie", name: "Knit beanie", slot: "hat", source: vox, owned: true, look: "beanie", colour: "#d08a2a" },
  { id: "tiara", name: "Silver tiara", slot: "hat", source: vox, owned: true, look: "crown", colour: "#d4d8e0" },
  { id: "sun_hat", name: "Straw sun hat", slot: "hat", source: vox, owned: true, look: "wide", colour: "#e8d08a" },
  { id: "nightcap", name: "Nightcap", slot: "hat", source: vox, owned: true, look: "cone", colour: "#8ab4e8", colour2: W },
  { id: "cowboy", name: "Cowboy hat", slot: "hat", source: vox, owned: true, look: "wide", colour: "#8a5a32" },
  { id: "crown", name: "Crown", slot: "hat", source: { kind: "earned", how: "Lead three raids your party wins" }, owned: false, look: "crown", colour: "#e8c040" },
  { id: "elf_hat", name: "Elf's hat", slot: "hat", source: { kind: "collection", name: "Christmas" }, owned: true, isNew: true, look: "cone", colour: "#2a8a4a", colour2: "#e8c040" },
  { id: "santa", name: "Santa hat", slot: "hat", source: { kind: "collection", name: "Christmas" }, owned: true, isNew: true, look: "cone", colour: "#c83a3a", colour2: W },

  // ---- face
  { id: "shades", name: "Shades", slot: "face", source: vox, owned: true, look: "shades", colour: K },
  { id: "glasses", name: "Glasses", slot: "face", source: vox, owned: true, look: "glasses", colour: K },
  { id: "eyepatch", name: "Eyepatch", slot: "face", source: vox, owned: true, look: "patch", colour: K },
  { id: "domino", name: "Domino mask", slot: "face", source: vox, owned: true, look: "shades", colour: "#1a1a2a" },

  // ---- neck
  { id: "neckerchief_red", name: "Red neckerchief", slot: "neck", source: vox, owned: true, look: "kerchief", colour: "#c8303a" },
  { id: "bell_collar", name: "Bell collar", slot: "neck", source: vox, owned: true, look: "bell", colour: "#c8303a", colour2: "#e8c040" },
  { id: "scarf", name: "Striped scarf", slot: "neck", source: { kind: "collection", name: "Christmas" }, owned: true, isNew: true, look: "scarf", colour: "#c83a3a", colour2: W },

  // ---- back
  { id: "cape_red", name: "Red cape", slot: "back", source: vox, owned: true, look: "cape", colour: "#c8302a" },
  { id: "cape_ermine", name: "Ermine cape", slot: "back", source: { kind: "earned", how: "Lead three raids your party wins" }, owned: false, look: "cape", colour: "#a82a3a", colour2: W },
  { id: "backpack", name: "Life-support pack", slot: "back", source: vox, owned: true, look: "pack", colour: "#dcdfe6" },
  { id: "satchel", name: "Satchel", slot: "back", source: vox, owned: true, look: "pack", colour: "#8a6a3a" },

  // ---- hand
  { id: "coffee", name: "Coffee", slot: "hand", source: vox, owned: true, look: "cup", colour: W },
  { id: "tuna", name: "Tin of tuna", slot: "hand", source: vox, owned: true, look: "can", colour: "#8ab4d8" },
  { id: "whisk", name: "Whisk", slot: "hand", source: vox, owned: true, look: "stick", colour: "#c4c8d0" },
  { id: "candy_cane", name: "Candy cane", slot: "hand", source: { kind: "collection", name: "Christmas" }, owned: true, isNew: true, look: "stick", colour: "#e83a3a" },
];

export const byId = (id: string | undefined) => WEARABLES.find((w) => w.id === id);

export type Worn = Partial<Record<Slot, string>>;

/** The look a player saved under a name. */
export interface Look {
  name: string;
  being: string;
  worn: Worn;
}

export const LOOKS: Look[] = [
  { name: "Kitchen", being: "cat_orange_tabby", worn: { body: "chef", hat: "toque", neck: "neckerchief_red", hand: "whisk" } },
  { name: "Up there", being: "blue", worn: { body: "astronaut", hat: "bubble_helmet", back: "backpack" } },
  { name: "Holiday", being: "senator", worn: { body: "elf_suit", hat: "santa", neck: "scarf", hand: "candy_cane" } },
];

// ---- the inventory options (section 6 of the design doc)

export interface Held {
  id: string;
  name: string;
  kind: "coin" | "deed" | "key" | "banner" | "trophy" | "wear";
  sub: string;
}

export const HELD: Held[] = [
  { id: "auth", name: "Authority", kind: "coin", sub: "1,240 AUTH" },
  { id: "isl", name: "Island shells", kind: "coin", sub: "86 SHL · the Islands" },
  { id: "deed1", name: "Plot by the lighthouse", kind: "deed", sub: "the Islands" },
  { id: "key1", name: "Portal to the Crypt", kind: "key", sub: "the yard" },
  { id: "ban1", name: "Banner of the Night Raid", kind: "banner", sub: "the Crypt" },
  { id: "tro1", name: "Crypt trophy", kind: "trophy", sub: "the Crypt" },
];

export interface BagSlot {
  id: string;
  name: string;
  count: number;
  /** data/items.json: group, stack size and value in copper coins */
  group: string;
  stack: number;
  value: number;
}

const it = (id: string, name: string, group: string, stack: number, value: number, count: number): BagSlot => ({ id, name, group, stack, value, count });

/** Your bag: the server's player_bag table (bins/vox-server/src/agents/shop.rs), shown in slots. */
export const BAG: (BagSlot | null)[] = [
  it("pickaxe", "Pickaxe", "tool", 1, 35, 1),
  it("axe", "Axe", "tool", 1, 30, 1),
  it("lantern", "Lantern", "tool", 1, 40, 1),
  it("fishing_rod", "Fishing rod", "tool", 1, 30, 1),
  it("bread", "Bread", "food", 32, 5, 6),
  it("cheese", "Cheese", "food", 32, 10, 2),
  it("carrot", "Carrot", "crop", 64, 2, 23),
  it("wheat", "Wheat", "crop", 64, 2, 64),
  it("wheat2", "Wheat", "crop", 64, 2, 17),
  it("pumpkin", "Pumpkin", "crop", 64, 8, 3),
  it("apple", "Apple", "fruit", 64, 3, 9),
  it("fish", "Fish", "food", 32, 6, 2),
  it("wool", "Wool", "animal", 64, 6, 12),
  it("honey", "Honey", "food", 32, 12, 1),
  it("ingot_iron", "Iron ingot", "material", 64, 25, 4),
  it("coal", "Coal", "material", 64, 4, 30),
  it("rope", "Rope", "material", 64, 4, 8),
  null,
  null,
  null,
  null,
  null,
  null,
  null,
];

/** The purse: copper coins, the bag's item coin_copper. */
export const PURSE = 312;

// ---- installations and collections

export interface Installation {
  id: string;
  name: string;
  channel: string;
  world: string;
  collections: string[];
}

export const INSTALLATIONS: Installation[] = [
  { id: "main", name: "Vox", channel: "stable", world: "Home", collections: ["christmas", "cosy-tiles"] },
  { id: "beta", name: "Vox (beta)", channel: "beta", world: "Limbo", collections: ["christmas"] },
];

export interface CollectionInfo {
  id: string;
  name: string;
  by: string;
  about: string;
  parts: string[];
  installed: boolean;
  version: string;
  update?: string;
  season?: string;
}

export const COLLECTIONS: CollectionInfo[] = [
  { id: "christmas", name: "Christmas", by: "Vox", about: "An elf's outfit, Santa and elf hats, a scarf, a candy cane and two emotes.", parts: ["wardrobe", "emotes"], installed: true, version: "3", update: "4", season: "December" },
  { id: "cosy-tiles", name: "Cosy tiles", by: "Vox", about: "Warmer wood and wool for the base blocks.", parts: ["tiles"], installed: true, version: "1" },
  { id: "space-age", name: "Space age", by: "Orbit crew", about: "Visors, jetpacks and a moon-walk emote.", parts: ["wardrobe", "emotes"], installed: false, version: "2" },
  { id: "night-sounds", name: "Night sounds", by: "Vox", about: "Crickets, owls and a far-off train for the dark worlds.", parts: ["ambience"], installed: false, version: "1" },
];
