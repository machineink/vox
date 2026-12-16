// The editor page's picture of the world, built from the client's events: the entity list
// (kept by seq, so a stale change never overwrites a newer one), the selection, who is here,
// and the latest refusal. Pure functions, so the page's state stays easy to reason about.
// A removed entity leaves a tombstone (its id and the seq of the removal), so a stale change
// from before the removal, arriving late, cannot bring it back.

import type { Item } from "../../api/types";
import { BIOME_IDS, MAX_PAINT_CELL, MAX_PAINT_SIDE } from "../../game/editor";
import type {
  Axis,
  BiomePaint,
  Brush,
  Change,
  Command,
  Component,
  Dest,
  Event,
  FillChoice,
  Node,
  Objective,
  Portal,
  Prop,
  Spawn,
  TemplateAnchor,
  Vec3,
  ViewChoice,
} from "../../game/editor";

export interface Row {
  entity: number;
  seq: number;
  component: Component;
}

export interface Entities {
  /** the live entities, by id */
  readonly rows: ReadonlyMap<number, Row>;
  /** removed entities, by id, with the seq of the removal: a change at or below it is stale */
  readonly gone: ReadonlyMap<number, number>;
}

/** An empty picture: what the page starts from, and what a new world (`ready`) starts from. */
export function cleared(): Entities {
  return { rows: new Map(), gone: new Map() };
}

/** Most player names the page keeps (the client sends at most this many; the page checks again). */
export const MAX_PLAYERS = 64;
/** Most characters of a player's name the page shows (the client cuts names the same way). */
export const MAX_NAME = 32;

/** Who else is in the world, and whether the link to it is up. `up` is null until the client has
 *  said (the header shows "connecting" until then). */
export interface Presence {
  players: string[];
  up: boolean | null;
}

/** Nobody known yet, and the link not yet reported. */
export function nobody(): Presence {
  return { players: [], up: null };
}

/** A name as the page shows it: control characters out, at most 32 characters (by code point),
 *  or "" when nothing is left. Names come from other players, so none is trusted. */
export function shownName(name: string): string {
  return [...name.replace(/\p{Cc}/gu, "")].slice(0, MAX_NAME).join("");
}

/** The others' names as the header lists them: each shown as `shownName` shows it, the empty ones
 *  left out, sorted, and at most 64 of them. */
export function playerNames(names: readonly string[]): string[] {
  return names
    .map(shownName)
    .filter((n) => n !== "")
    .sort()
    .slice(0, MAX_PLAYERS);
}

/** The presence after an event: the list on `here`, the link on `link`. Any other event leaves
 *  it as it was (the same object). */
export function presenceOf(p: Presence, e: Event): Presence {
  switch (e.type) {
    case "here":
      return { ...p, players: playerNames(e.players) };
    case "link":
      return { ...p, up: e.up };
    default:
      return p;
  }
}

/** A box the Box tool has marked, as the client reports it (`Event::Box`): its corners, both cells
 *  of the box (inclusive), its cell count, and the reason the rules refuse it (null: they allow it). */
export interface BoxSpan {
  min: Vec3;
  max: Vec3;
  cells: number;
  why: string | null;
}

/** What a finished box fill wrote (`Event::FillDone`): cells changed, and cells left unwritten. */
export interface FillDone {
  changed: number;
  left: number;
}

/** The author's rights (`Event::Rights`): may edit any box, and how many plots they may build in. */
export interface Rights {
  editor: boolean;
  plots: number;
}

/** The Paste tool's options. The page sets them when it sends them (the client sends no event back
 *  for them), and a new world resets them. `turn` is quarter turns about the vertical axis. */
export interface PasteMode {
  turn: 0 | 1 | 2 | 3;
  mirror: boolean;
  air: boolean;
}

/** The Paste tool's options at the start: no turn, no mirror, air not pasted. */
function startPaste(): PasteMode {
  return { turn: 0, mirror: false, air: false };
}

/** The editor's tool state. The fill mode, brush and paste options are the page's own (the client sends
 *  no event back for them), so the page sets them when it sends them. The slice, view, play, box, last
 *  fill, rights and clipboard are the client's: the page takes them from its events (the keys V, P and
 *  the slice change them too). The page also sets the view and play when it sends them, so the header
 *  does not wait for the echo. */
export interface ToolState {
  fillMode: FillChoice;
  /** the block a Replace fill writes over; null until one is chosen */
  replaceFrom: string | null;
  brush: Brush;
  /** the top layer of the slice, or null when it is off */
  slice: number | null;
  view: ViewChoice;
  playing: boolean;
  box: BoxSpan | null;
  lastFill: FillDone | null;
  rights: Rights | null;
  /** the clipboard's size in blocks and how many of its cells are not air (`copy_done`); null before a copy */
  clip: { size: Vec3; solid: number } | null;
  paste: PasteMode;
  /** the last template save the world answered (`template_saved`); cleared by a new copy */
  templateSaved: boolean;
}

/** The start: a Solid fill, one-block brush, no slice, the orbit view, editing (not playing), no box,
 *  nothing filled yet, rights not yet known, nothing copied, and the paste options at their start. */
export function startTools(): ToolState {
  return {
    fillMode: "solid",
    replaceFrom: null,
    brush: "block",
    slice: null,
    view: "orbit",
    playing: false,
    box: null,
    lastFill: null,
    rights: null,
    clip: null,
    paste: startPaste(),
    templateSaved: false,
  };
}

/** The tool state after an event. Any other event leaves it as it was (the same object). A new world
 *  (`ready`) drops the box and the last fill, since both belong to the world they were made in, and
 *  goes back to a Solid fill with no Replace block: the new palette may not have the old one. */
export function toolStateOf(t: ToolState, e: Event): ToolState {
  switch (e.type) {
    case "ready":
      return { ...t, fillMode: "solid", replaceFrom: null, box: null, lastFill: null, clip: null, paste: startPaste(), templateSaved: false };
    case "box":
      // a new box (none was shown) starts afresh: the last fill's count belongs to the old one
      return { ...t, box: { min: e.min, max: e.max, cells: e.cells, why: e.why }, lastFill: t.box === null ? null : t.lastFill };
    case "no_box":
      return { ...t, box: null };
    case "fill_done":
      // an undo or redo answers with a null ref: it is not the page's fill, so it has no count to show
      return e.ref === null ? t : { ...t, lastFill: { changed: e.changed, left: e.left } };
    case "slice":
      return { ...t, slice: e.top };
    case "view":
      return { ...t, view: e.mode };
    case "play":
      return { ...t, playing: e.on };
    case "rights":
      return { ...t, rights: { editor: e.editor, plots: e.plots } };
    case "copy_done":
      return { ...t, clip: { size: e.size, solid: e.solid }, templateSaved: false };
    case "template_saved":
      return { ...t, templateSaved: true };
    default:
      return t;
  }
}

/** One block, in metres (`vox_core::BLOCK_M`). A quarter of a metre, so every size below is exact in
 *  binary. The bridge does not send it, so the page holds the same number. */
export const BLOCK_M = 0.25;

/** A box's size in blocks along x, y and z. Its corners are cells of the box, so each side is the
 *  difference plus one. */
export function boxSize(b: Pick<BoxSpan, "min" | "max">): [number, number, number] {
  return [b.max[0] - b.min[0] + 1, b.max[1] - b.min[1] + 1, b.max[2] - b.min[2] + 1];
}

/** The page's command for a fill mode. `from` is sent only with Replace: the other modes do not read
 *  it, and the bridge's command has the field for Replace alone. */
export const fillModeCommand = (mode: FillChoice, from: string | null): Command => ({
  type: "fill_mode",
  mode,
  from: mode === "replace" ? from : null,
});

export const brushCommand = (size: Brush): Command => ({ type: "brush", size });

/** A layer to slice at, or null to turn the slice off. */
export const sliceCommand = (top: number | null): Command => ({ type: "slice", top });

export const viewCommand = (mode: ViewChoice): Command => ({ type: "view", mode });

export const playCommand = (on: boolean): Command => ({ type: "play", on });

/** Sends the Box tool's box, with the page's ref for it (the client answers with `fill_done` carrying it). */
export const fillCommand = (ref: number): Command => ({ type: "fill", ref });

/** Sends the Box tool's box as a copy, with the page's ref for it (the client answers with `copy_done` carrying it). */
export const copyCommand = (ref: number): Command => ({ type: "copy", ref });

/** What the Save as template form holds. `ground` is how the ground meets it (0 pad, 1 terrace, 2 stilts, 3 ignore). */
export interface TemplateForm {
  name: string;
  tags: string[];
  ground: number;
  anchors: TemplateAnchor[];
}

/** Saves the clipboard as a template on a host that allows it; the client answers `template_saved` with the ref, or refuses it. */
export const saveTemplateCommand = (ref: number, f: TemplateForm): Command => ({
  type: "save_template",
  name: f.name,
  tags: f.tags,
  ground: f.ground,
  anchors: f.anchors,
  ref,
});

/** A form's name, tags (comma or space separated) and anchors as the server will take them: whether they are all in order. */
export function templateFormProblem(f: TemplateForm): string | null {
  const ok = (s: string) => /^[a-z0-9_]{1,32}$/.test(s);
  if (!ok(f.name)) return "Name: 1 to 32 lower-case letters, digits or _";
  if (f.tags.length > 8 || !f.tags.every(ok)) return "Tags: up to 8, each 1 to 32 lower-case letters, digits or _";
  if (f.anchors.length > 32 || !f.anchors.every((a) => ok(a.name))) return "Anchors: each needs a name (lower-case letters, digits or _)";
  return null;
}

/** Splits a tag field into tags: commas and spaces separate them, empty ones are dropped. */
export const tagsOf = (text: string): string[] => text.split(/[\s,]+/).filter((t) => t !== "");

/** Sends the Paste tool's options: set before the click, so the outline can follow them. */
export const pasteModeCommand = (paste: PasteMode): Command => ({
  type: "paste_mode",
  turn: paste.turn,
  mirror: paste.mirror,
  air: paste.air,
});

/** Sends a paste at the held spot, with the page's ref for it (the client answers with `fill_done` carrying it). */
export const pasteCommand = (ref: number): Command => ({ type: "paste", ref });

/** A clipboard's size after a turn: x and z swap on an odd number of quarter turns. */
export function turnedSize(size: Vec3, turn: number): Vec3 {
  return turn % 2 === 1 ? [size[2], size[1], size[0]] : [size[0], size[1], size[2]];
}


/** The price of a portal, in Authority: the directory's COST_PORTAL (bins/vox-directory/src/game.rs). */
export const PORTAL_COST = 30;

/** Undo and Redo of the author's own changes: how many steps each stack holds, and what the next
 *  step on each would do to a paid portal: a new purchase (`buys`) or a Remove that refunds only in
 *  the portal's first minute (`takesBack`). Nothing is known until the editor says. */
export interface History {
  undo: number;
  redo: number;
  undoBuys: boolean;
  undoTakesBack: boolean;
  redoBuys: boolean;
  redoTakesBack: boolean;
}

/** No steps and nothing known: the buttons start empty. */
export function historyNone(): History {
  return { undo: 0, redo: 0, undoBuys: false, undoTakesBack: false, redoBuys: false, redoTakesBack: false };
}

/** The depths after an event: the `history` event replaces them. Any other event leaves them as
 *  they were (the same object). */
export function historyOf(h: History, e: Event): History {
  return e.type === "history"
    ? {
        undo: e.undo,
        redo: e.redo,
        undoBuys: e.undo_buys,
        undoTakesBack: e.undo_takes_back,
        redoBuys: e.redo_buys,
        redoTakesBack: e.redo_takes_back,
      }
    : h;
}

/** The actions the page asks the user to confirm first. `buy` is a new purchase of a paid portal;
 *  `take-back` is a Remove of one (refunded only in its first minute). */
export type ConfirmKind = "remove" | "build" | "buy" | "take-back";

/** One of Undo and Redo in the header: whether it can be pressed, and the confirm it asks first
 *  (`kind`, null when it does not ask). */
export interface HistoryButton {
  enabled: boolean;
  kind: ConfirmKind | null;
}

/** Undo and Redo as the header shows them. Each waits for the link (nothing is enabled while it is
 *  down; while it is not yet known, the buttons follow the depths) and is empty with no step to take.
 *  A paid next step asks first, whatever the link: a buy or a take-back, whichever it is. */
export function historyButtons(h: History, up: boolean | null): { undo: HistoryButton; redo: HistoryButton } {
  const linked = up !== false;
  const kindOf = (buys: boolean, takesBack: boolean): ConfirmKind | null => (buys ? "buy" : takesBack ? "take-back" : null);
  return {
    undo: { enabled: linked && h.undo > 0, kind: kindOf(h.undoBuys, h.undoTakesBack) },
    redo: { enabled: linked && h.redo > 0, kind: kindOf(h.redoBuys, h.redoTakesBack) },
  };
}

/** What a key for undo or redo does. A paid step is never sent here: its key opens the same confirm
 *  its button opens (`triggerReady`: the button is there and enabled), and only that confirm sends
 *  it, once accepted. */
export type StepAction = "send" | "confirm" | "ignore";

export function stepAction(button: HistoryButton, triggerReady: boolean): StepAction {
  if (!button.enabled) return "ignore";
  if (button.kind === null) return "send";
  return triggerReady ? "confirm" : "ignore";
}

/** The question a confirm asks before an action. A paid (keyed) portal is the one that says removing
 *  it refunds only in its first minute; Build says how far back undo still reaches; the two history
 *  kinds say what putting a paid portal back costs (a new purchase) or what taking one back refunds. */
export function confirmTextFor(kind: ConfirmKind, keyed: boolean): string {
  if (kind === "build") return "Build this node into blocks? You can undo the build, but not redo it.";
  if (kind === "buy") return `This puts the portal back as a new purchase: ${PORTAL_COST} Authority.`;
  if (kind === "take-back") return "Taking back a paid portal refunds its Authority only if it was placed in the last minute.";
  return keyed ? "Removing a paid portal refunds its Authority only if it was placed in the last minute." : "Remove this from the world?";
}

/** Applies a batch of changes. A change older than the row it would replace, or older than the
 *  removal of its entity, is dropped. */
export function applyChanges(entities: Entities, changes: Change[]): Entities {
  const rows = new Map(entities.rows);
  const gone = new Map(entities.gone);
  for (const c of changes) {
    const have = rows.get(c.entity);
    if (have && have.seq > c.seq) continue;
    const removed = gone.get(c.entity);
    if (removed !== undefined && removed >= c.seq) continue;
    if (c.component === null) {
      rows.delete(c.entity);
      gone.set(c.entity, c.seq);
    } else {
      rows.set(c.entity, { entity: c.entity, seq: c.seq, component: c.component });
      gone.delete(c.entity);
    }
  }
  return { rows, gone };
}

/** The kind of an entity's component: "Portal", "Spawn", "Objective" or "Settings". */
export function kindOf(component: Component): string {
  return Object.keys(component)[0] ?? "Unknown";
}

/** A short label for the entity list and the inspector heading. A prop shows its catalogue name. */
export function labelOf(row: Row, catalogue: readonly PropEntry[] = []): string {
  const c = row.component;
  if ("Portal" in c) return `Portal "${c.Portal.name}"`;
  if ("Prop" in c) return `Prop "${propNameOf(c.Prop.prop, catalogue)}"`;
  if ("Node" in c) return `${c.Node.kind} (node)`;
  if ("BiomePaint" in c) return `${biomeName(c.BiomePaint.biome)} (painted biome)`;
  if ("Objective" in c) return `Objective "${c.Objective.name}"`;
  if ("Spawn" in c) return "Spawn";
  if ("Trigger" in c) return `Trigger "${c.Trigger.name}"`;
  return "Settings";
}

/** Sorts rows by kind, then by entity id, so the list keeps its order between batches. */
export function sortedRows(entities: Entities): Row[] {
  const order = ["Portal", "Prop", "Objective", "Spawn", "Settings", "Node", "BiomePaint", "Trigger"];
  return [...entities.rows.values()].sort(
    (a, b) => order.indexOf(kindOf(a.component)) - order.indexOf(kindOf(b.component)) || a.entity - b.entity,
  );
}

// ---- Edits in flight -------------------------------------------------------------------------
// The page numbers each edit it sends with a `ref`, and keeps the command until the client
// answers. A `done` takes the edit out; a refusal keeps it with the reason, so its form can show
// it. A refusal of `Unavailable` can be retried: the same command, with the same `ref`, so the
// client reuses its edit id and nothing is charged twice.

/** One edit the page has sent. */
export interface Edit {
  ref: number;
  command: Command;
  status: "sent" | "refused";
  /** the client's reason ("Unavailable", "Changed", ...) when refused */
  why?: string;
  /** the text to show the author when refused */
  text?: string;
}

/** The open edits, by `ref`. An edit that is done is not here. */
export type Edits = ReadonlyMap<number, Edit>;

/** Records an edit as sent. The send itself is the caller's. */
export function sentEdit(edits: Edits, ref: number, command: Command): Edits {
  return new Map(edits).set(ref, { ref, command, status: "sent" });
}

/** Records that an edit was refused, with the reason and its text. Unknown refs are ignored. */
export function refuseEdit(edits: Edits, ref: number, why: string, text: string): Edits {
  const cur = edits.get(ref);
  if (!cur) return edits;
  return new Map(edits).set(ref, { ...cur, status: "refused", why, text });
}

/** Applies the client's answer to an edit: `done` takes it out, a refusal records it. Events
 *  for refs that aren't open edits are left alone. */
export function settleEdit(edits: Edits, e: Event): Edits {
  if (e.type === "done") {
    if (!edits.has(e.ref)) return edits;
    const next = new Map(edits);
    next.delete(e.ref);
    return next;
  }
  if (e.type === "refused" && e.ref !== null) return refuseEdit(edits, e.ref, e.why, e.text);
  return edits;
}

/** The command a retry resends (the same command, the same ref), or undefined when the edit
 *  isn't refused as Unavailable. */
export function retryCommand(edits: Edits, ref: number): Command | undefined {
  const e = edits.get(ref);
  return e?.status === "refused" && e.why === "Unavailable" ? e.command : undefined;
}

/** Marks a refused edit as sent again, before its retry goes out. */
export function resendEdit(edits: Edits, ref: number): Edits {
  const cur = edits.get(ref);
  if (!cur) return edits;
  return new Map(edits).set(ref, { ref: cur.ref, command: cur.command, status: "sent" });
}

/** Lets go of an edit (its form was closed or sent again). */
export function dropEdit(edits: Edits, ref: number): Edits {
  if (!edits.has(ref)) return edits;
  const next = new Map(edits);
  next.delete(ref);
  return next;
}

// ---- Portal forms ----------------------------------------------------------------------------
// The inspector and the new-portal form hold their fields as text, and turn them into a Portal
// only when every number is finite. Destinations are the same in both.

/** A portal's yaw is one of the four quarter turns. */
export const YAWS = [0, 90, 180, 270] as const;

/** Where a doorway leads, as the form's kind. */
export type DestKind = "World" | "Pair" | "Here" | "Url" | "Dungeon";

/** The destinations a Basic editor may choose; Advanced adds the rest. */
const BASIC_KINDS: DestKind[] = ["World", "Pair"];
const ADVANCED_KINDS: DestKind[] = ["World", "Pair", "Here", "Url", "Dungeon"];

/** The destination kinds to offer: the mode's, and the current one even when the mode lacks it
 *  (so an existing doorway shows what it is). */
export function destKinds(advanced: boolean, current: DestKind): DestKind[] {
  const kinds = advanced ? ADVANCED_KINDS : BASIC_KINDS;
  return kinds.includes(current) ? kinds : [...kinds, current];
}

export interface DestForm {
  kind: DestKind;
  /** a world's id (World) */
  world: string;
  /** another portal's key, as text (Pair) */
  key: string;
  /** the address (Url) */
  url: string;
  /** the dungeon's name (Dungeon) */
  dungeon: string;
  /** where arrivals land (Here, Url, Dungeon), as text */
  arrive: [string, string, string];
}

export interface PortalForm {
  name: string;
  /** the middle of the sill, as text */
  at: [string, string, string];
  axis: Axis;
  /** degrees, as the select's text */
  yaw: string;
  /** width and height, as text */
  size: [string, string];
  dest: DestForm;
}

/** A new portal's place, from the Portal tool's `spot` event. */
export interface Spot {
  at: Vec3;
  axis: Axis;
  size: [number, number];
}

/** A check's answer: the value, or a sentence to show the author. */
export type Built<T> = { ok: true; value: T } | { ok: false; error: string };

const fail = (error: string): { ok: false; error: string } => ({ ok: false, error });

/** A number from a text field, or null when it isn't a finite number. */
export function numberOf(s: string): number | null {
  const t = s.trim();
  if (t === "") return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

/** A position as three text fields. */
export const textOf = (v: Vec3): [string, string, string] => [String(v[0]), String(v[1]), String(v[2])];

function vecOf(v: readonly string[], what: string): Built<Vec3> {
  const n = v.map(numberOf);
  const [x, y, z] = n;
  if (x === null || x === undefined || y === null || y === undefined || z === null || z === undefined) {
    return fail(`${what} needs three numbers.`);
  }
  return { ok: true, value: [x, y, z] };
}

/** The form for a destination. `arrive` is the default for the kinds that need one. */
export function destFormOf(d: Dest, arrive: Vec3): DestForm {
  const base: DestForm = { kind: "World", world: "", key: "", url: "", dungeon: "", arrive: textOf(arrive) };
  if ("World" in d) return { ...base, kind: "World", world: d.World.world };
  if ("Pair" in d) return { ...base, kind: "Pair", key: String(d.Pair.key) };
  if ("Here" in d) return { ...base, kind: "Here", arrive: textOf(d.Here.arrive) };
  if ("Url" in d) return { ...base, kind: "Url", url: d.Url.url, arrive: textOf(d.Url.arrive) };
  return { ...base, kind: "Dungeon", dungeon: d.Dungeon.name, arrive: textOf(d.Dungeon.arrive) };
}

/** A destination from its form. */
export function destOf(f: DestForm): Built<Dest> {
  switch (f.kind) {
    case "World":
      return f.world ? { ok: true, value: { World: { world: f.world } } } : fail("Choose a world.");
    case "Pair": {
      const key = numberOf(f.key);
      return key !== null && Number.isSafeInteger(key) && key >= 0
        ? { ok: true, value: { Pair: { key } } }
        : fail("Choose one of your portals.");
    }
    case "Here": {
      const arrive = vecOf(f.arrive, "Arrival");
      return arrive.ok ? { ok: true, value: { Here: { arrive: arrive.value } } } : arrive;
    }
    case "Url": {
      // the address is checked by the world (':port' or '/w/<id>/ws'), which says why it refuses
      const url = f.url.trim();
      if (!url) return fail("Give the address to lead to.");
      const arrive = vecOf(f.arrive, "Arrival");
      return arrive.ok ? { ok: true, value: { Url: { url, arrive: arrive.value } } } : arrive;
    }
    case "Dungeon": {
      const name = f.dungeon.trim();
      if (!name) return fail("Give the dungeon's name.");
      if (!DUNGEON_NAME.test(name)) return fail("A dungeon's name is 1 to 64 of a-z, 0-9, _ and -.");
      const arrive = vecOf(f.arrive, "Arrival");
      return arrive.ok ? { ok: true, value: { Dungeon: { name, arrive: arrive.value } } } : arrive;
    }
  }
}

/** A dungeon's name, as the server checks it (`vox-core::edit`): 1 to 64 of a-z, 0-9, _ and -. */
const DUNGEON_NAME = /^[a-z0-9_-]{1,64}$/;

/** The longest portal name, in characters (`vox-core::entity::MAX_NAME`). */
export const MAX_PORTAL_NAME = 32;

/** The size a Basic builder may give a portal, in blocks: width and height, each a range
 * (inclusive). 2 to 4 m wide and 3 to 8 m tall at quarter-metre blocks (the directory's limits).
 * The world's copy is vox-core::edit::BASIC_PORTAL_*_M; a Rust test reads these two lines and checks them. */
export const BASIC_WIDTH: readonly [number, number] = [8, 16];
export const BASIC_HEIGHT: readonly [number, number] = [12, 32];

/** The size bounds as a hint for the form. */
export const BASIC_SIZE_HINT = `${BASIC_WIDTH[0]} to ${BASIC_WIDTH[1]} wide, ${BASIC_HEIGHT[0]} to ${BASIC_HEIGHT[1]} tall`;

/** The form for an existing portal. */
export function portalFormOf(p: Portal): PortalForm {
  return {
    name: p.name,
    at: textOf(p.at),
    axis: p.axis,
    yaw: String(p.yaw),
    size: [String(p.size[0]), String(p.size[1])],
    dest: destFormOf(p.to, p.at),
  };
}

/** The form for a new portal at a spot, with no destination chosen yet. */
export function newPortalForm(spot: Spot): PortalForm {
  return {
    name: "",
    at: textOf(spot.at),
    axis: spot.axis,
    yaw: "0",
    size: [String(spot.size[0]), String(spot.size[1])],
    dest: destFormOf({ World: { world: "" } }, spot.at),
  };
}

/** A portal from its form. `level` and `key` come from what the portal already is (or the new
 *  portal's world, and no key). A Basic builder's size is checked against the Basic bounds here,
 *  before anything is sent; an Advanced builder's size is left to the world's own checks. `yaw` is
 *  the turn the portal has now: Apply keeps it even when it is not a quarter turn, so an edit that
 *  does not touch the turn does not change it. */
export function portalOf(
  f: PortalForm,
  base: { level: string; key: number | null; yaw?: number },
  advanced: boolean,
): Built<Portal> {
  const name = f.name.trim();
  if (!name) return fail("Give the portal a name.");
  if ([...name].length > MAX_PORTAL_NAME) return fail(`The name is at most ${MAX_PORTAL_NAME} characters.`);
  const at = vecOf(f.at, "Position");
  if (!at.ok) return at;
  const w = numberOf(f.size[0]);
  const h = numberOf(f.size[1]);
  if (w === null || h === null) return fail("Size needs two numbers.");
  if (!advanced && (w < BASIC_WIDTH[0] || w > BASIC_WIDTH[1] || h < BASIC_HEIGHT[0] || h > BASIC_HEIGHT[1])) {
    return fail(`In Basic a portal is ${BASIC_SIZE_HINT}.`);
  }
  const yaw = numberOf(f.yaw);
  // a finite number only (numberOf); a quarter turn, or the turn the portal already has
  const kept = yaw !== null && yaw === base.yaw;
  if (yaw === null || (!(YAWS as readonly number[]).includes(yaw) && !kept)) {
    return fail("Turn it to 0, 90, 180 or 270 degrees.");
  }
  const to = destOf(f.dest);
  if (!to.ok) return to;
  return {
    ok: true,
    value: { name, at: at.value, axis: f.axis, size: [w, h], yaw, level: base.level, to: to.value, key: base.key },
  };
}

/** What an editor may change on a portal. A player's portal (keyed) is read-only to an Advanced
 *  editor, who may not change other people's portals; its name is read-only to everyone. A level
 *  file's portal (keyless) is read-only to a Basic builder: the server refuses Builders any keyless
 *  portal (`vox-core::edit`). */
export function rightsFor(advanced: boolean, keyed: boolean): { editable: boolean; nameEditable: boolean } {
  if (advanced ? keyed : !keyed) return { editable: false, nameEditable: false };
  return { editable: true, nameEditable: !keyed };
}

/** A portal the player may pair with: one of their keys, without this portal's own key. */
export interface PortalKey {
  key: number;
  label: string;
}

/** The player's portal keys from the inventory, leaving out `exclude` (this portal's own key). */
export function portalKeys(items: readonly Item[], exclude: number | null): PortalKey[] {
  const out: PortalKey[] = [];
  for (const i of items) {
    if (i.kind !== "key" || typeof i.ref !== "number" || i.ref === exclude) continue;
    out.push({ key: i.ref, label: i.world_name ? `${i.name} (in ${i.world_name})` : i.name });
  }
  return out;
}

/** An inspector's form after a reload: its fields from the portal as it now is, and the seq it
 *  now expects (the seq the entity has now, so the next edit is not refused as Changed). */
export function reloaded(portal: Portal, seq: number): { form: PortalForm; expect: number } {
  return { form: portalFormOf(portal), expect: seq };
}

// ---- Following an entity ---------------------------------------------------------------------
// An inspector's form is built from the entity's value when it opens. The entity can change
// underneath it (a drag with the handles, another editor): then a form with no edits of its own
// takes the new value and seq, and a form with edits keeps them and asks for a Reload. The seq of
// the form's own Apply is taken without the form's text (the author keeps what they typed).

/** Whether two forms (or other plain values) hold the same fields, key by key. `rounded` also
 *  takes a number that is the other one rounded to a 32-bit float: the server keeps a portal's
 *  position, size and turn as f32, so the value it sends back is that rounding of what was sent. */
export function sameValue(a: unknown, b: unknown, rounded = false): boolean {
  if (a === b) return true;
  if (rounded && typeof a === "number" && typeof b === "number") return Math.fround(a) === b;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((x, i) => sameValue(x, b[i], rounded));
  }
  if (typeof a === "object" && a !== null && typeof b === "object" && b !== null && !Array.isArray(a) && !Array.isArray(b)) {
    const ka = Object.keys(a);
    const kb = Object.keys(b);
    return (
      ka.length === kb.length &&
      ka.every((k) => k in b && sameValue((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k], rounded))
    );
  }
  return false;
}

/** What a form does when its entity's seq changes. `keep`: nothing to do (the form already holds
 *  this seq). `adopt`: take `expect` as the seq to send; `form` (when given) replaces the fields.
 *  `conflict`: the entity changed under edits the form holds; keep both and ask for a Reload. */
export type Follow<F> = { action: "keep" } | { action: "adopt"; expect: number; form?: F } | { action: "conflict" };

/** Decides how a form follows its entity. `form` is what the author has, `base` the form of the
 *  value the form was last in step with, `fresh` the form of the entity's value now, `seq` the
 *  entity's seq now and `expectSeq` the seq the form sends. `own` is true when the change is the
 *  form's own Apply coming back. */
export function followState<F>(i: {
  form: F;
  base: F;
  fresh: F;
  seq: number;
  expectSeq: number;
  own: boolean;
}): Follow<F> {
  if (i.seq === i.expectSeq) return { action: "keep" };
  if (i.own) return { action: "adopt", expect: i.seq };
  if (!sameValue(i.form, i.base)) return { action: "conflict" };
  return { action: "adopt", expect: i.seq, form: i.fresh };
}

/** The line a refused edit shows: a Changed refusal asks for a reload; any other shows the
 *  client's text. */
export function refusalLine(e: Edit): string {
  return e.why === "Changed" ? "Changed by someone else — reload to see it." : (e.text ?? "");
}

/** The command that creates a portal. */
export const createPortal = (portal: Portal, ref: number): Command => ({
  type: "create",
  component: { Portal: portal },
  ref,
});

/** The command that changes an entity's portal, expecting the seq the author saw. */
export const setPortal = (entity: number, portal: Portal, expect: number, ref: number): Command => ({
  type: "set",
  entity,
  component: { Portal: portal },
  expect,
  ref,
});

/** The command that removes an entity, expecting the seq the author saw. */
export const removePortal = (entity: number, expect: number, ref: number): Command => ({
  type: "remove",
  entity,
  expect,
  ref,
});

// ---- Rows by kind ----------------------------------------------------------------------------

/** The kinds an advanced panel edits. */
export type PanelKind = "Spawn" | "Objective" | "Settings";

/** A row whose component is of kind K, so its data is typed. */
export type RowOf<K extends "Portal" | PanelKind> = Row & { component: Extract<Component, Record<K, unknown>> };

/** The first row of a kind (a world has at most one Settings and, by the editor's forms, one
 *  Spawn and one Objective per click), or undefined. */
export function rowOfKind<K extends "Portal" | PanelKind>(entities: Entities, kind: K): RowOf<K> | undefined {
  for (const r of entities.rows.values()) if (kind in r.component) return r as RowOf<K>;
  return undefined;
}

/** The command that adds an entity. */
export const createEntity = (component: Component, ref: number): Command => ({ type: "create", component, ref });

/** The command that replaces an entity's component, expecting the seq the author saw. */
export const setEntity = (entity: number, component: Component, expect: number, ref: number): Command => ({
  type: "set",
  entity,
  component,
  expect,
  ref,
});

/** The command that removes an entity, expecting the seq the author saw. */
export const removeEntity = (entity: number, expect: number, ref: number): Command => ({
  type: "remove",
  entity,
  expect,
  ref,
});

// ---- World settings, spawn and objective -----------------------------------------------------
// Forms for the Settings entity (the world's level JSON), the Spawn and the Objective. As the
// portal forms, each turns its text into a value only when every number is finite and in range.
// The settings form edits a copy of the JSON it opened on, so every key it does not show (portals,
// cameras, anything unknown) is written back as it was.

/** A Settings entity's JSON, at most this many bytes (`vox-core::entity::MAX_SETTINGS`). */
export const MAX_SETTINGS_BYTES = 16 * 1024;
/** An objective's radius, in blocks, at most this (`vox-core::entity::MAX_RADIUS`). */
export const MAX_RADIUS = 512;
/** A prop's position is in 5 cm units: this many to a quarter-metre block
 * (`vox-core::entity::PROP_UNITS_PER_BLOCK`). */
export const UNITS_PER_BLOCK = 5;
/** The hotbar holds this many blocks at most. */
export const MAX_HOTBAR = 9;
/** The weather value that means "an object written in the text field". */
export const CUSTOM_WEATHER = "custom";

/** A level's settings: a JSON object. */
export type Json = Record<string, unknown>;

const isJsonObj = (v: unknown): v is Json => typeof v === "object" && v !== null && !Array.isArray(v);
const isFiniteNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const isStr = (v: unknown): v is string => typeof v === "string";
/** A number as a text field shows it, or empty when it is not one. */
const numText = (v: unknown): string => (isFiniteNum(v) ? String(v) : "");
const colourText = (v: unknown): [string, string, string] => {
  const c: string[] = Array.isArray(v) && v.length === 3 ? v.map(numText) : ["", "", ""];
  return [c[0] ?? "", c[1] ?? "", c[2] ?? ""];
};

/** A Settings entity's JSON as an object, or a sentence to show when it is not one. */
export function settingsOf(json: string): Built<Json> {
  let v: unknown;
  try {
    v = JSON.parse(json);
  } catch {
    return fail("The world's settings are not valid JSON.");
  }
  return isJsonObj(v) ? { ok: true, value: v } : fail("The world's settings are not an object.");
}

/** The four ways off an atlas tile, in the order the form lists them (`vox-core::terrain::EDGES`). */
export type Edge = "east" | "west" | "south" | "north";
const EDGE_STEPS: readonly [Edge, number, number][] = [
  ["east", 1, 0],
  ["west", -1, 0],
  ["south", 0, 1],
  ["north", 0, -1],
];

/** The edges an atlas tile can have: those whose next tile lies inside the map. */
export function possibleEdges(tile: readonly [number, number], size: readonly [number, number]): Edge[] {
  return EDGE_STEPS.filter(([, dx, dz]) => {
    const i = tile[0] + dx;
    const j = tile[1] + dz;
    return i >= 0 && j >= 0 && i < size[0] && j < size[1];
  }).map(([e]) => e);
}

/** Opens or closes an edge of a tile. Opening an edge the tile cannot have changes nothing. The
 *  list keeps the order east, west, south, north, and any other names it holds stay after them. */
export function withEdge(edges: readonly string[], edge: Edge, open: boolean, possible: readonly Edge[]): string[] {
  if (open && !possible.includes(edge)) return [...edges];
  const names = new Set(edges);
  if (open) names.add(edge);
  else names.delete(edge);
  const known = EDGE_STEPS.map(([e]) => e).filter((e) => names.has(e));
  return [...known, ...edges.filter((e) => !EDGE_STEPS.some(([k]) => k === e))];
}

const isPair = (v: unknown): v is [number, number] => Array.isArray(v) && v.length === 2 && v.every(isFiniteNum);

/** The atlas tile a settings object names (its place and the map's size), or null when it names none. */
export function atlasOf(obj: Json): { tile: [number, number]; size: [number, number] } | null {
  const a = obj.atlas;
  if (!isJsonObj(a) || !isPair(a.tile) || !isPair(a.size)) return null;
  return { tile: a.tile, size: a.size };
}

/** The settings form: what the panel shows and edits. Every field is text, read by `settingsJsonOf`. */
export interface SettingsForm {
  sky: string;
  /** hours, as text */
  time: string;
  /** a preset's name, CUSTOM_WEATHER (the JSON below), or "" when the world sets none */
  weather: string;
  weatherJson: string;
  clouds: string;
  /** the relief amount, as text (the rest of `relief` is kept) */
  relief: string;
  /** null when the world has no water */
  water: { colour: [string, string, string]; swell: string; opacity: string } | null;
  hotbar: string[];
  /** the atlas edges that lead on (checked in the panel only on an atlas tile) */
  edges: string[];
}

/** The form for a settings object. */
export function settingsFormOf(obj: Json): SettingsForm {
  const weather = obj.weather;
  const water = obj.water;
  const relief = isJsonObj(obj.relief) ? obj.relief : {};
  const atlas = isJsonObj(obj.atlas) ? obj.atlas : {};
  // the edges the tile can have; a stored name it cannot have is left out (the server refuses it)
  const tile = atlasOf(obj);
  const possible: readonly string[] = tile ? possibleEdges(tile.tile, tile.size) : [];
  // an atlas with no `edges` key has every edge open (the server reads it so), so the form shows them all
  return {
    sky: isStr(obj.sky) ? obj.sky : "",
    time: numText(obj.time),
    weather: isStr(weather) ? weather : isJsonObj(weather) ? CUSTOM_WEATHER : "",
    weatherJson: isJsonObj(weather) ? JSON.stringify(weather, null, 2) : "",
    clouds: numText(obj.clouds),
    relief: numText(relief.amount),
    water: isJsonObj(water)
      ? { colour: colourText(water.colour), swell: numText(water.swell), opacity: numText(water.opacity) }
      : null,
    hotbar: Array.isArray(obj.hotbar) ? obj.hotbar.filter(isStr) : [],
    // without a tile and size the possible edges are unknown, so stored ones are kept as they are;
    // a repeated name is kept once (the server refuses repeats)
    edges: Array.isArray(atlas.edges)
      ? [...new Set(atlas.edges.filter((e): e is string => isStr(e) && (tile === null || possible.includes(e))))]
      : [...possible],
  };
}

/** Whether two edge lists hold the same names (order aside). */
const sameNames = (a: readonly string[], b: readonly string[]): boolean =>
  a.length === b.length && a.every((x) => b.includes(x));

/** A setting's number from its text: null when empty (its key is then left out), or a sentence
 *  when it is not a number in range. */
function optNumber(s: string, what: string, lo: number, hi: number): Built<number | null> {
  if (s.trim() === "") return { ok: true, value: null };
  const n = numberOf(s);
  if (n === null) return fail(`${what} needs a number.`);
  if (n < lo || n > hi) return fail(`${what} is ${lo} to ${hi}.`);
  return { ok: true, value: n };
}

/** The settings JSON after the form's edits: a copy of `base` with the form written over it, every
 *  key the form does not show kept as it was, and an empty field leaving its key out. Refused when
 *  the text is over MAX_SETTINGS_BYTES. The ranges are the world's own: it clamps the water's swell
 *  to 0 to 3 and its opacity to 0 to 1 (`vox-world::outdoors::water_look`). */
export function settingsJsonOf(base: Json, f: SettingsForm): Built<string> {
  const out: Json = { ...base };
  const put = (key: string, v: unknown): void => {
    if (v === null) delete out[key];
    else out[key] = v;
  };

  const sky = f.sky.trim();
  put("sky", sky === "" ? null : sky);

  const time = optNumber(f.time, "Time", 0, 24);
  if (!time.ok) return time;
  put("time", time.value);

  if (f.weather === "") {
    put("weather", null);
  } else if (f.weather === CUSTOM_WEATHER) {
    let w: unknown;
    try {
      w = JSON.parse(f.weatherJson);
    } catch {
      return fail("The custom weather must be JSON.");
    }
    if (!isJsonObj(w)) return fail("The custom weather must be a JSON object.");
    put("weather", w);
  } else {
    put("weather", f.weather);
  }

  const clouds = optNumber(f.clouds, "Clouds", 0, 1);
  if (!clouds.ok) return clouds;
  put("clouds", clouds.value);

  const amount = optNumber(f.relief, "Relief", 0, 1);
  if (!amount.ok) return amount;
  if (amount.value === null) {
    if (isJsonObj(base.relief)) {
      const r = { ...base.relief };
      delete r.amount;
      out.relief = r;
    }
  } else {
    out.relief = { ...(isJsonObj(base.relief) ? base.relief : {}), amount: amount.value };
  }

  if (f.water === null) {
    put("water", null);
  } else {
    const colour: number[] = [];
    for (const s of f.water.colour) {
      const n = numberOf(s);
      if (n === null || n < 0 || n > 1) return fail("The water's colour is three numbers from 0 to 1.");
      colour.push(n);
    }
    const swell = numberOf(f.water.swell);
    if (swell === null || swell < 0 || swell > 3) return fail("The water's swell is 0 to 3 metres.");
    const opacity = numberOf(f.water.opacity);
    if (opacity === null || opacity < 0 || opacity > 1) return fail("The water's opacity is 0 to 1.");
    out.water = { ...(isJsonObj(base.water) ? base.water : {}), colour, swell, opacity };
  }

  if (f.hotbar.length > MAX_HOTBAR) return fail(`The hotbar holds ${MAX_HOTBAR} blocks at most.`);
  put("hotbar", f.hotbar.length === 0 ? null : [...f.hotbar]);

  // an atlas with no `edges` key keeps none unless the form changed the edges: a written [] would
  // close every edge, where the server reads a missing key as all open
  if (isJsonObj(base.atlas)) {
    const atlas: Json = { ...base.atlas };
    if (Array.isArray(base.atlas.edges) || !sameNames(f.edges, settingsFormOf(base).edges)) atlas.edges = [...f.edges];
    out.atlas = atlas;
  }

  const text = JSON.stringify(out);
  const bytes = new TextEncoder().encode(text).length;
  if (bytes > MAX_SETTINGS_BYTES) return fail(`The settings are ${bytes} bytes; the most is ${MAX_SETTINGS_BYTES}.`);
  return { ok: true, value: text };
}

/** A spawn's form: where a player starts (feet, blocks) and the turn in degrees. */
export interface SpawnForm {
  at: [string, string, string];
  yaw: string;
}

/** The form for a spawn; a new one starts at the marked spot, or at the origin. */
export function spawnFormOf(s: Spawn | undefined, spot: Spot | undefined): SpawnForm {
  if (s) return { at: textOf(s.at), yaw: String(s.yaw) };
  return { at: textOf(spot?.at ?? [0, 0, 0]), yaw: "0" };
}

/** A spawn from its form. */
export function spawnOf(f: SpawnForm): Built<Spawn> {
  const at = vecOf(f.at, "Position");
  if (!at.ok) return at;
  const yaw = numberOf(f.yaw);
  if (yaw === null) return fail("Turn needs a number of degrees.");
  return { ok: true, value: { at: at.value, yaw } };
}

/** An objective's form: its name, where it is (feet, blocks) and how near counts (blocks). */
export interface ObjectiveForm {
  name: string;
  at: [string, string, string];
  radius: string;
}

/** The form for an objective; a new one starts at the marked spot, with no radius chosen. */
export function objectiveFormOf(o: Objective | undefined, spot: Spot | undefined): ObjectiveForm {
  if (o) return { name: o.name, at: textOf(o.at), radius: String(o.radius) };
  return { name: "", at: textOf(spot?.at ?? [0, 0, 0]), radius: "" };
}

/** An objective from its form. The name is as long as a portal's name (MAX_PORTAL_NAME). */
export function objectiveOf(f: ObjectiveForm): Built<Objective> {
  const name = f.name.trim();
  if (!name) return fail("Give the objective a name.");
  if ([...name].length > MAX_PORTAL_NAME) return fail(`The name is at most ${MAX_PORTAL_NAME} characters.`);
  const at = vecOf(f.at, "Position");
  if (!at.ok) return at;
  const radius = numberOf(f.radius);
  if (radius === null || radius <= 0 || radius > MAX_RADIUS) {
    return fail(`The radius is more than 0 and at most ${MAX_RADIUS} blocks.`);
  }
  return { ok: true, value: { name, at: at.value, radius } };
}

// The prop catalogue: the accepted props the server publishes as data/props/catalogue.json (the
// shape `vox-format::prop::Catalogue` writes). The page only lists them; the client checks a
// chosen prop's hash against the world's own rules.

/** One accepted prop in the catalogue. */
export interface PropEntry {
  /** the catalogue's key for the prop */
  id: string;
  /** the prop's version hash: 32 hex characters, as the prop command carries it */
  hash: string;
  name: string;
  tags: string[];
}

/** The largest catalogue the page reads, in bytes: a bigger response is not read. */
export const MAX_CATALOGUE_BYTES = 1024 * 1024;
const MAX_CATALOGUE_TAGS = 64;
const MAX_CATALOGUE_TAG = 32;
const PROP_HASH = /^[0-9a-fA-F]{32}$/;

/** The catalogue's props, read strictly: an entry with a bad hash, name or tags is skipped, and
 *  anything that is not the catalogue's shape yields none. */
export function readCatalogue(json: unknown): PropEntry[] {
  if (!isJsonObj(json) || !isJsonObj(json.props)) return [];
  const out: PropEntry[] = [];
  for (const [id, v] of Object.entries(json.props)) {
    if (!isJsonObj(v) || !isStr(v.hash) || !PROP_HASH.test(v.hash) || !isStr(v.name)) continue;
    const tags = v.tags;
    if (!Array.isArray(tags) || tags.length > MAX_CATALOGUE_TAGS) continue;
    if (!tags.every((t) => isStr(t) && [...t].length <= MAX_CATALOGUE_TAG)) continue;
    out.push({ id, hash: v.hash, name: v.name, tags: [...tags] });
  }
  return out;
}

/** The entries whose name or a tag contains the text (case-insensitive); all when it is blank. */
export function filterCatalogue(entries: readonly PropEntry[], text: string): PropEntry[] {
  const q = text.trim().toLowerCase();
  if (!q) return [...entries];
  return entries.filter((e) => e.name.toLowerCase().includes(q) || e.tags.some((t) => t.toLowerCase().includes(q)));
}

// ---- Props: the placed ones, and the form that places or changes one ------------------------

/** The most characters a prop's readable text may have (`MAX_PROP_TEXT` in vox-core). */
export const MAX_PROP_TEXT = 140;
/** The largest channel a switch or light may listen to (a u16). */
const MAX_PROP_CHANNEL = 65535;

/** A prop's 16 bytes as the lowercase hex the catalogue and the bridge use (32 characters). */
export function propHex(bytes: readonly number[]): string {
  return bytes.map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** A prop's 16 bytes from its 32 hex characters. The hex has been checked where it came in. */
export function propBytes(hex: string): number[] {
  const out: number[] = [];
  for (let i = 0; i < hex.length; i += 2) out.push(parseInt(hex.slice(i, i + 2), 16));
  return out;
}

/** The catalogue's name for a placed prop, or "unknown prop" with the first 8 hex characters of its
 *  hash when the catalogue has no such prop (a prop from a level file, or one since removed). */
export function propNameOf(bytes: readonly number[], catalogue: readonly PropEntry[]): string {
  const hex = propHex(bytes);
  return catalogue.find((e) => e.hash.toLowerCase() === hex)?.name ?? `unknown prop ${hex.slice(0, 8)}`;
}

/** A prop the Prop tool marked a spot for: the chosen catalogue prop (its hash as hex), where it
 *  would stand (5 cm units) and its turn (15 degree steps). */
export interface PropSpot {
  prop: string;
  at: [number, number, number];
  yaw: number;
}

/** A new prop at a spot, before the form adds its look, state, text and channel. The server stamps
 *  the owner, so a new prop carries none. */
export function newPropAt(spot: PropSpot): Prop {
  return { prop: propBytes(spot.prop), at: spot.at, yaw: spot.yaw, variant: 0, state: 0, channel: null, text: null, owner: null };
}

/** A placed prop's form: its look, state, readable text and channel, as the text fields show them. */
export interface PropForm {
  variant: string;
  state: string;
  text: string;
  channel: string;
}

/** The form for a placed prop, as it stands. */
export function propFormOf(p: Prop): PropForm {
  return {
    variant: String(p.variant),
    state: String(p.state),
    text: p.text ?? "",
    channel: p.channel === null ? "" : String(p.channel),
  };
}

/** A whole number from a text field, from 0 to `max`, or null. */
function codeOf(s: string, max: number): number | null {
  const t = s.trim();
  if (!/^\d+$/.test(t)) return null;
  const n = Number(t);
  return n <= max ? n : null;
}

/** A prop from its form, on the prop it stands on: the form sets the look, state, text and (in
 *  Advanced) channel, and keeps the rest of `base`, its owner included. Blank text is no text; a
 *  Basic form keeps the channel it has, since only Advanced sets it. */
export function propOf(form: PropForm, base: Prop, advanced: boolean): Built<Prop> {
  const variant = codeOf(form.variant, 7);
  if (variant === null) return fail("The look is a number from 0 to 7.");
  const state = codeOf(form.state, 7);
  if (state === null) return fail("The state is a number from 0 to 7.");
  const text = form.text.trim();
  if ([...text].length > MAX_PROP_TEXT) return fail(`The text is at most ${MAX_PROP_TEXT} characters.`);
  if (/\p{Cc}/u.test(text)) return fail("The text cannot have control characters.");
  let channel = base.channel;
  if (advanced) {
    if (form.channel.trim() === "") {
      channel = null;
    } else {
      channel = codeOf(form.channel, MAX_PROP_CHANNEL);
      if (channel === null) return fail("The channel is a number from 0 to 65535, or blank.");
    }
  }
  return {
    ok: true,
    value: { ...base, variant, state, channel, text: text === "" ? null : text },
  };
}

// ---- Graph nodes: the form that sets one, and the form that adds one ------------------------
// A node is an Advanced entity: its kind, how far it is refined, its footprint, its recipe (JSON)
// and its seed. The form turns its text into a node only when each number is a whole number in
// range and the recipe is JSON of the shape the vox-art recipes read (checked here when present;
// the server checks all of it and its refusal is shown as it comes).

/** The most characters a node's kind may have (`MAX_KIND` in vox-core). */
export const MAX_NODE_KIND = 32;
/** The most bytes a node's recipe may have (`MAX_RECIPE` in vox-core). */
export const MAX_NODE_RECIPE = 16 * 1024;
/** The largest node seed: the largest whole number a JavaScript number holds exactly. */
const MAX_NODE_SEED = 2 ** 53 - 1;
// ---- Painted biomes ---------------------------------------------------------------------------

/** A biome's name as the page shows it (`ash_wastes` → "Ash wastes", `beach` → "Island beach"). */
export function biomeName(id: string): string {
  if (id === "beach") return "Island beach";
  const s = id.replace(/_/g, " ");
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** A painted biome's form: its biome, its corner and its size in 4 m cells, as the fields show them. */
export interface BiomeForm {
  biome: string;
  at: [string, string];
  size: [string, string];
}

/** The form for a painted biome, as it stands. */
export function biomeFormOf(b: BiomePaint): BiomeForm {
  return { biome: b.biome, at: [String(b.at[0]), String(b.at[1])], size: [String(b.size[0]), String(b.size[1])] };
}

/** The form for a new painted biome: 16 cells (64 m) on a side, centred on the marked spot (or
 *  the origin), a forest. A cell is 16 blocks. */
export function newBiomeFormOf(spot: Spot | undefined): BiomeForm {
  const cell = (blocks: number) => Math.floor(blocks / 16);
  const at = spot ? [cell(spot.at[0]) - 8, cell(spot.at[2]) - 8] : [-8, -8];
  return { biome: "forest", at: [String(at[0]), String(at[1])], size: ["16", "16"] };
}

/** A painted biome from its form, or the first problem as a sentence. */
export function biomePaintOf(f: BiomeForm): Built<BiomePaint> {
  if (!(BIOME_IDS as readonly string[]).includes(f.biome)) return fail("Pick a biome.");
  // a blank field is not 0
  const num = (v: string) => (v.trim() === "" ? Number.NaN : Number(v.trim()));
  const [ax, az] = [num(f.at[0]), num(f.at[1])];
  const corner = (n: number) => Number.isInteger(n) && Math.abs(n) < MAX_PAINT_CELL;
  if (!corner(ax) || !corner(az)) return fail("The corner is two whole numbers of cells.");
  const [sx, sz] = [num(f.size[0]), num(f.size[1])];
  const side = (n: number) => Number.isInteger(n) && n >= 1 && n <= MAX_PAINT_SIDE;
  if (!side(sx) || !side(sz)) return fail(`The size is two whole numbers of cells, 1 to ${MAX_PAINT_SIDE} each.`);
  return { ok: true, value: { at: [ax, az], size: [sx, sz], biome: f.biome } };
}

/** How far a node may be refined, 0 (intent) to this (dressing) (`MAX_DETAIL` in vox-core). */
const MAX_NODE_DETAIL = 4;
/** The most blocks a node's side may be (`MAX_NODE_SIDE` in vox-core). */
const MAX_NODE_SIDE = 64;
/** The scales a recipe may name (`vox-art::recipe::RecipeScale`, snake_case). */
const RECIPE_SCALES = ["fine", "prop", "world"];

/** A node's form: its kind, detail, footprint (blocks), recipe text and seed, as the fields show them. */
export interface NodeForm {
  kind: string;
  detail: string;
  at: [string, string, string];
  size: [string, string, string];
  recipe: string;
  seed: string;
}

/** The form for a node, as it stands. */
export function nodeFormOf(n: Node): NodeForm {
  return {
    kind: n.kind,
    detail: String(n.detail),
    at: textOf(n.at),
    size: textOf(n.size),
    recipe: n.recipe ?? "",
    seed: String(n.seed),
  };
}

/** The form for a new node: its footprint starts at the marked spot (rounded down to whole blocks)
 *  or at the origin, it is 8 blocks on a side, is not refined, has no recipe and gets a random seed. */
export function newNodeFormOf(spot: Spot | undefined): NodeForm {
  const at: Vec3 = spot ? [Math.floor(spot.at[0]), Math.floor(spot.at[1]), Math.floor(spot.at[2])] : [0, 0, 0];
  return {
    kind: "",
    detail: "0",
    at: textOf(at),
    size: ["8", "8", "8"],
    recipe: "",
    seed: String(Math.floor(Math.random() * 2 ** 31)),
  };
}

/** A whole number of blocks from three text fields (a position: any whole number in the i32 range). */
function blocksOf(v: readonly string[], what: string): Built<Vec3> {
  const at = vecOf(v, what);
  if (!at.ok) return at;
  const ok = at.value.every((n) => Number.isInteger(n) && n >= -(2 ** 31) && n <= 2 ** 31 - 1);
  return ok ? at : fail(`${what} needs whole numbers of blocks.`);
}

/** A recipe's problem as a sentence, or null when the page's checks pass. The page checks that it is
 *  JSON of at most MAX_NODE_RECIPE bytes with no control character but a line break or tab, and the
 *  fields the vox-art recipes read when they are present (version, scale, seed, size). */
export function recipeProblem(text: string): string | null {
  if (new TextEncoder().encode(text).length > MAX_NODE_RECIPE) return `The recipe is at most ${MAX_NODE_RECIPE} bytes.`;
  if (/\p{Cc}/u.test(text.replace(/[\n\t]/g, ""))) {
    return "The recipe cannot have control characters, other than line breaks and tabs.";
  }
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    return "The recipe is not valid JSON.";
  }
  if (!isJsonObj(json)) return "The recipe must be a JSON object.";
  const whole = (v: unknown, max: number): boolean => Number.isInteger(v) && (v as number) >= 0 && (v as number) <= max;
  if ("version" in json && !whole(json.version, 65535)) return "The recipe's version is a whole number.";
  if ("scale" in json && !(isStr(json.scale) && RECIPE_SCALES.includes(json.scale))) {
    return 'The recipe\'s scale is "fine", "prop" or "world".';
  }
  if ("seed" in json && !whole(json.seed, MAX_NODE_SEED)) return "The recipe's seed is a whole number.";
  if ("size" in json && !(Array.isArray(json.size) && json.size.length === 3 && json.size.every((s) => whole(s, 65535)))) {
    return "The recipe's size is three whole numbers.";
  }
  return null;
}

/** A node from its form. `parent` is the node it sits in, which the form does not change; a blank
 *  recipe is no recipe. */
export function nodeOf(f: NodeForm, parent: number | null): Built<Node> {
  const kind = f.kind.trim();
  if (!/^[a-z0-9_]+$/.test(kind)) return fail("The kind is a name of lower-case letters, digits and underscores.");
  if (kind.length > MAX_NODE_KIND) return fail(`The kind is at most ${MAX_NODE_KIND} characters.`);
  const detail = codeOf(f.detail, MAX_NODE_DETAIL);
  if (detail === null) return fail(`The detail is a whole number from 0 to ${MAX_NODE_DETAIL}.`);
  const at = blocksOf(f.at, "Position");
  if (!at.ok) return at;
  const sides = f.size.map((s) => codeOf(s, MAX_NODE_SIDE));
  if (!sides.every((s) => s !== null && s >= 1)) {
    return fail(`The size is three whole numbers of blocks, 1 to ${MAX_NODE_SIDE} each.`);
  }
  const [sx, sy, sz] = sides as [number, number, number];
  const seed = codeOf(f.seed, MAX_NODE_SEED);
  if (seed === null) return fail(`The seed is a whole number from 0 to ${MAX_NODE_SEED}.`);
  const recipe = f.recipe.trim() === "" ? null : f.recipe;
  if (recipe !== null) {
    const problem = recipeProblem(recipe);
    if (problem) return fail(problem);
  }
  return { ok: true, value: { kind, detail, at: at.value, size: [sx, sy, sz], parent, recipe, seed } };
}
