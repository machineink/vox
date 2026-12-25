// What the directory's API sends back (directory/src/lib.rs, game.rs, people.rs).

import type { Through } from "../features/oauth/through";

export type Site = "steam" | "discord" | (string & {});

export interface Character {
  model: string;
  wear: string[];
}

export interface Me {
  name?: string;
  character?: Character | null;
  sign_in_with?: Site[];
  /** Where this site signs in when the directory is on another host (ADR 0009). */
  sign_in_through?: Through[];
  /** Creating an account needs an alpha code (B7). */
  alpha_gate?: boolean;
  /** Creating an account asks for a birth month (B6). */
  age_gate?: boolean;
  /** The account's tag, shown as Name#0420 (ADR 0011). */
  tag?: string;
  /** The account holds a verified email (B2). */
  email_verified?: boolean;
  linked?: Site[];
  /** Unix seconds: when the name may next change (capitals-only changes are always allowed). */
  rename_after?: number | null;
}

export interface CastMember {
  model: string;
  name: string;
  group: string;
  portrait: string;
  about?: string;
  /** one character in several outfits (build_catalogue.py FAMILIES): its id, its name, this outfit */
  family?: string;
  family_name?: string;
  outfit?: string;
  /** a cat's coat: what its family picker calls it */
  coat?: string;
}

/** The six places something is worn (ADR 0022). */
export type Slot = "hat" | "face" | "hand" | "body" | "back" | "neck";

export interface WardrobeItem {
  id: string;
  slot: Slot;
  label: string;
  file: string;
  /** a body outfit: its file for each body shape (data/wardrobe.json) */
  files?: Partial<Record<"standard" | "wide" | "peanut", string>>;
  /** display only: the other items the outfit is meant to go with */
  set?: string[];
}

export interface Catalogue {
  characters: CastMember[];
  wardrobe: WardrobeItem[];
  /** model file → body shape (data/body_fit.json), when the directory sends it */
  body_fit?: Record<string, string>;
}

export interface Download {
  label: string;
  url: string;
}

export interface WorldEntry {
  /** what its server calls it ("yard"): the key for world-scoped API calls */
  id: string;
  /** the name people see ("The Yard") */
  name: string;
  url: string;
}

export interface Worlds {
  worlds?: WorldEntry[];
  downloads?: Download[];
  /** The sign-in sites offered here; the edge answers a signed-out /api/me with the same list. */
  sign_in_with?: Site[];
  sign_in_through?: Through[];
}

export interface Token {
  token: string;
  name: string;
  character: Character;
  worlds: WorldEntry[];
}

export interface Balance {
  code: string;
  amount: number;
}

export interface LedgerLine {
  code: string;
  amount: number;
  memo: string;
  at: number;
  with?: string | null;
}

export interface Wallet {
  balances: Balance[];
  earning: { today: number; daily: number; minutes_per: number; edits_per: number };
  ledger: LedgerLine[];
}

export type ItemKind = "coin" | "deed" | "key" | "banner" | "trophy" | "wear";

export interface Item {
  id: string;
  kind: ItemKind;
  name: string;
  code?: string;
  amount?: number;
  slot?: Slot;
  worn?: boolean;
  world?: string;
  world_name?: string;
  acquired?: number;
  ref?: number;
  // what else the directory says about it, by kind
  detail: {
    about?: string;
    area?: { x0: number; x1: number; z0: number; z1: number };
    shared_with?: { id: number; name: string } | null;
    to_name?: string;
    raid_on?: string;
    party?: string;
    with?: number;
  };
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

export interface Inventory {
  items: Item[];
  /** null when the worlds' host could not be asked */
  bag?: Bag | null;
}

export interface Feats {
  authority: number;
  costs: { plot: number; portal: number; currency: number; raid: number };
  places: { world: string; world_name: string; seen: number; in_your_plot: boolean }[];
  worlds: { id: string; name: string }[];
  owned_worlds: { world: string; world_name: string; currency?: string | null }[];
}

export interface Friend {
  name: string;
  model: string;
}

export interface CrewMember {
  name: string;
  leads: boolean;
}

export interface Raid {
  state: "on" | "won" | "lost" | (string & {});
  world_name: string;
  together: number;
  needed: number;
  ends: number;
}

export interface Crew {
  id: number;
  /** its URN, for invite links (C5) */
  urn?: string;
  kind: "group" | "party";
  name: string;
  members: CrewMember[];
  invited: string[];
  you_lead: boolean;
  raid?: Raid | null;
}

export interface People {
  asking: string[];
  asked: string[];
  friends: Friend[];
  invites: { crew: number; kind: "group" | "party"; name: string; by: string }[];
  crews: Crew[];
}
