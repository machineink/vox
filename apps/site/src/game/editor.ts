// The editor bridge on the page's side: the TypeScript mirror of `vox-world::editor::bridge`
// (Command and Event, serde, `#[serde(tag = "type")]`) and of the components they carry
// (`vox-core::entity`). editor.samples.json is the written record of one sample of every variant;
// editor.test.ts parses it against these guards, so the two can't drift silently.
//
// Numbers: ids and sequence numbers are JSON numbers, exact below 2^53 (they stay well under).
// Optional Rust fields (`Option<T>`) are always sent, as null when empty, so every field here is
// required in the guards.
//
// Strict and lenient: the page's commands are checked strictly (exactly the keys the bridge
// defines, and exactly one tag in a component or destination: the bridge is ours, so an extra
// field is a bug). The client's events are read leniently and normalised: extra fields are
// dropped, and in a component or destination holding several tags the first known one in a fixed
// order is kept and the rest are dropped. A change whose component has no tag this page knows
// (a later phase's Prop, say) is filtered out while the rest of its batch still applies.
//
// `ref` (create, set, remove, and on refused and done): a number the page picks for an edit. The
// client answers with `done` when the server applied it, or `refused` with the same `ref`.
// Sending the same `ref` again after an Unavailable refusal is a retry, never charged twice.
// Options: `ref` may be absent on a command (the edit is then never reported as done), and on
// a refused event (a refusal the client made itself, or for an edit sent without one).

import { editorCommand } from "./wasm";

export type Vec3 = [number, number, number];
export type Tool = "select" | "blocks" | "portal" | "prop" | "node" | "box" | "paste";
/** How a box fill writes its cells; `clear` is a solid fill of air (`FillChoice`). */
export type FillChoice = "solid" | "hollow" | "walls" | "replace" | "clear";
/** The Blocks tool's brush: one block, or a cube one, two or four metres on a side (`Brush`). */
export type Brush = "block" | "m1" | "m2" | "m4";
/** The editor's view mode (`ViewChoice`). */
export type ViewChoice = "orbit" | "plan";
export type Axis = "X" | "Z";

/** Where a doorway leads (`vox-core::entity::Dest`, externally tagged). */
export type Dest =
  | { Here: { arrive: Vec3 } }
  | { World: { world: string } }
  | { Pair: { key: number } }
  | { Dungeon: { name: string; arrive: Vec3 } }
  | { Url: { url: string; arrive: Vec3 } };

export interface Portal {
  name: string;
  /** the middle of the sill, blocks */
  at: Vec3;
  axis: Axis;
  /** width and height, blocks */
  size: [number, number];
  /** degrees */
  yaw: number;
  level: string;
  to: Dest;
  key: number | null;
}

export interface Spawn {
  /** feet, blocks */
  at: Vec3;
  /** degrees */
  yaw: number;
}

export interface Objective {
  name: string;
  /** feet, blocks */
  at: Vec3;
  /** how near counts, blocks; more than zero */
  radius: number;
}

export interface Settings {
  /** the level's `world` object as JSON text, without its `portals` and `objective` keys */
  json: string;
}

/** A placed prop (`vox-core::entity::Prop`). `prop` is the catalogue hash as 16 bytes (the bridge's
 *  command carries it as 32 hex characters). `at` is in 5 cm units, integers. `owner` is set by the
 *  server; the page sends null on create and the value it read on set, so a read owner that is not a
 *  safe integer is read as null (the server keeps the real owner whatever is sent). */
export interface Prop {
  prop: number[];
  at: [number, number, number];
  /** facing, 15 degree steps: 0 to 23 */
  yaw: number;
  /** 0 to 7 */
  variant: number;
  /** 0 to 7 */
  state: number;
  channel: number | null;
  /** at most 140 characters, no control characters */
  text: string | null;
  owner: number | null;
}

/** A graph node (`vox-core::entity::Node`): what it is (`kind`, a snake_case name), how far it has
 *  been refined (`detail`, 0 to 4), its footprint (`at`, the minimum corner, blocks; `size`, blocks,
 *  each side 1 to 64), the node it sits in (`parent`), its recipe (JSON text, or null until it has
 *  one) and its seed (a safe integer, so the page holds it exactly). */
export interface Node {
  kind: string;
  detail: number;
  at: [number, number, number];
  size: [number, number, number];
  parent: number | null;
  recipe: string | null;
  seed: number;
}

/** The biomes a world may paint, by id (`data/biomes.json`, the order it lists them; a test
 *  checks the two agree). */
export const BIOME_IDS = ["meadow", "forest", "desert", "tundra", "swamp", "ash_wastes", "beach", "sea", "space", "mountain", "alpine", "ice_cap", "jungle", "savanna", "deep_ocean", "cinder", "salt_flats", "regolith"] as const;
/** Most cells along one side of a painted biome (`MAX_PAINT_SIDE`): 64 cells of 4 m. */
export const MAX_PAINT_SIDE = 64;
/** How far from the origin a painted biome's corner may be, in cells (`MAX_PAINT_CELL`). */
export const MAX_PAINT_CELL = 2 ** 24;

/** A painted biome (`vox-core::entity::BiomePaint`): a rectangle of 4 m cells (`at`, its corner
 *  with the lowest x and z; `size`, 1 to 64 cells each way) that is the named biome over whatever
 *  the world's map says. The newest wins where paintings overlap. */
export interface BiomePaint {
  at: [number, number];
  size: [number, number];
  biome: string;
}

/** Most characters in a trigger's name (`MAX_NAME`, as the other names). */
export const MAX_TRIGGER_NAME = 32;
/** Most bytes in a trigger's function name (`MAX_FUNC`): a Luau name of letters, digits and `_`. */
export const MAX_FUNC = 32;
/** Most bytes of a trigger's parameters, JSON text (`MAX_PARAMS`). */
export const MAX_PARAMS = 4096;
/** Deepest a trigger's parameters may nest, the outer object counting 1 (`MAX_PARAMS_DEPTH`). */
export const MAX_PARAMS_DEPTH = 8;
/** Most characters in the reason a trigger was switched off (`MAX_OFF`). */
export const MAX_OFF = 160;
/** How far from the origin a box corner may be, in blocks (`MAX_TRIGGER_COORD`, 2^20). */
export const MAX_TRIGGER_COORD = 2 ** 20;
/** Most cells along one side of a box watch (`MAX_BOX_SIDE`). */
export const MAX_BOX_SIDE = 64;
/** Longest a timer waits, in seconds (`MAX_EVERY_S`). */
export const MAX_EVERY_S = 3600;

/** What a trigger watches (`vox-core::trigger::Watch`, externally tagged). A box is whole cells,
 *  inclusive; a prop is a placed prop's entity number; a channel is 0 to 65535; a timer waits
 *  `every_s` seconds. */
export type Watch =
  | { Box: { min: [number, number, number]; max: [number, number, number] } }
  | { Prop: { prop: number } }
  | { Channel: { channel: number } }
  | { Timer: { every_s: number } };

/** What makes a trigger run (`vox-core::trigger::On`, a unit variant per name). */
export type On = "Enter" | "Leave" | "Use" | "State" | "Signal" | "Tick";

/** A script trigger (`vox-core::trigger::Trigger`). `script` is the script's hash as 16 bytes;
 *  `params` is a JSON object as text; `owner` is set by the server (the page sends back what it
 *  read); `off` is the reason the runtime switched it off, null while it is on. */
export interface Trigger {
  name: string;
  watch: Watch;
  on: On[];
  script: number[];
  func: string;
  params: string;
  owner: number | null;
  enabled: boolean;
  off: string | null;
}

/** The events a watch may listen to (`Watch::allows`). */
export function watchAllows(w: Watch, on: On): boolean {
  if ("Box" in w) return on === "Enter" || on === "Leave";
  if ("Prop" in w) return on === "Use" || on === "State";
  if ("Channel" in w) return on === "Signal";
  return on === "Tick";
}

/** The first reason a trigger breaks `Trigger::validate`'s checks (caps, the watch's box or timer,
 *  the events against the watch), or null when it passes. The form and the guard both use it. */
export function triggerProblem(t: Trigger): string | null {
  const bytes = (s: string) => new TextEncoder().encode(s).length;
  if ([...t.name].length > MAX_TRIGGER_NAME) return `A name is at most ${MAX_TRIGGER_NAME} characters.`;
  if (/\p{Cc}/u.test(t.name)) return "A name has no control characters.";
  if (bytes(t.func) > MAX_FUNC || !/^[A-Za-z_][A-Za-z0-9_]*$/.test(t.func)) {
    return `The function name is a Luau name: letters, digits and _, at most ${MAX_FUNC}.`;
  }
  if (bytes(t.params) > MAX_PARAMS) return `The parameters are at most ${MAX_PARAMS} bytes.`;
  let params: unknown;
  try {
    params = JSON.parse(t.params);
  } catch {
    return "The parameters are JSON text.";
  }
  if (typeof params !== "object" || params === null || Array.isArray(params)) {
    return "The parameters are a JSON object.";
  }
  if (jsonDepth(params) > MAX_PARAMS_DEPTH) return `The parameters nest at most ${MAX_PARAMS_DEPTH} deep.`;
  if (t.off !== null && ([...t.off].length > MAX_OFF || /\p{Cc}/u.test(t.off))) {
    return `The reason is at most ${MAX_OFF} characters, with no control characters.`;
  }
  if (t.enabled && t.off !== null) return "A trigger that is on has no reason it is off.";
  const w = t.watch;
  if ("Box" in w) {
    const { min, max } = w.Box;
    if (![...min, ...max].every((c) => Number.isSafeInteger(c) && Math.abs(c) <= MAX_TRIGGER_COORD)) {
      return "The box's corners are whole blocks, at most 2^20 from the origin.";
    }
    for (let i = 0; i < 3; i++) {
      if (min[i]! > max[i]!) return "The box's low corner is past its high corner.";
      const side = max[i]! - min[i]! + 1;
      if (side < 1 || side > MAX_BOX_SIDE) return `Each side of a box is 1 to ${MAX_BOX_SIDE} blocks.`;
    }
  } else if ("Timer" in w) {
    const e = w.Timer.every_s;
    if (!Number.isInteger(e) || e < 1 || e > MAX_EVERY_S) return `A timer waits 1 to ${MAX_EVERY_S} seconds.`;
  } else if ("Channel" in w) {
    const c = w.Channel.channel;
    if (!Number.isInteger(c) || c < 0 || c > 0xffff) return "A channel is a number from 0 to 65535.";
  }
  if (t.on.length === 0) return "A trigger listens to at least one event.";
  for (let i = 0; i < t.on.length; i++) {
    const on = t.on[i]!;
    if (!watchAllows(w, on)) return `This watch does not listen to ${on}.`;
    if (t.on.indexOf(on) !== i) return `${on} is listed twice.`;
  }
  return null;
}

/** How deeply parsed JSON nests: a scalar is 0, an array or object one more than its deepest child. */
function jsonDepth(v: unknown): number {
  if (typeof v !== "object" || v === null) return 0;
  const kids = Object.values(v);
  return 1 + kids.reduce((m, k) => Math.max(m, jsonDepth(k)), 0);
}

const isTriggerWatch = (v: unknown): v is Watch => {
  const t = tagged(v);
  if (!t) return false;
  const [tag, body] = t;
  switch (tag) {
    case "Box":
      return exact(body, ["min", "max"]) && isIntVec3(body.min) && isIntVec3(body.max);
    case "Prop":
      return exact(body, ["prop"]) && isU32(body.prop);
    case "Channel":
      return exact(body, ["channel"]) && isU16(body.channel);
    case "Timer":
      return exact(body, ["every_s"]) && isU16(body.every_s);
    default:
      return false;
  }
};

const ON_NAMES: readonly On[] = ["Enter", "Leave", "Use", "State", "Signal", "Tick"];

/** A trigger as a component carries it: exactly its fields, and `triggerProblem` passes. */
function isTrigger(v: unknown): v is Trigger {
  return (
    exact(v, ["name", "watch", "on", "script", "func", "params", "owner", "enabled", "off"]) &&
    isStr(v.name) &&
    isTriggerWatch(v.watch) &&
    Array.isArray(v.on) &&
    v.on.every((o) => ON_NAMES.includes(o as On)) &&
    isPropBytes(v.script) &&
    isStr(v.func) &&
    isStr(v.params) &&
    isOpt(v.owner, isU64) &&
    typeof v.enabled === "boolean" &&
    isOpt(v.off, isStr) &&
    triggerProblem(v as unknown as Trigger) === null
  );
}

/** Reads a trigger from an event, or null when a field is missing or the trigger breaks its checks. */
function readTrigger(v: unknown): Trigger | null {
  if (!has(v, ["name", "watch", "on", "script", "func", "params", "owner", "enabled", "off"])) return null;
  const owner = isU64(v.owner) ? v.owner : null;
  const t: Trigger = {
    name: v.name as string,
    watch: v.watch as Watch,
    on: v.on as On[],
    script: v.script as number[],
    func: v.func as string,
    params: v.params as string,
    owner,
    enabled: v.enabled as boolean,
    off: (v.off as string | null) ?? null,
  };
  return isTriggerWatch(t.watch) && Array.isArray(t.on) && isPropBytes(t.script) && isStr(t.name) && isStr(t.func) &&
    isStr(t.params) && typeof t.enabled === "boolean" && isOpt(t.off, isStr) && triggerProblem(t) === null
    ? t
    : null;
}

/** One entity's data (`vox-core::entity::Component`, externally tagged). */
export type Component =
  | { Portal: Portal }
  | { Spawn: Spawn }
  | { Objective: Objective }
  | { Settings: Settings }
  | { Prop: Prop }
  | { Node: Node }
  | { BiomePaint: BiomePaint }
  | { Trigger: Trigger };

/** Most bytes a command may be as JSON text (`vox-world::editor::bridge::MAX_COMMAND_BYTES`). The
 *  bridge refuses a bigger one before it reads it, with a refusal that has no ref. */
export const MAX_COMMAND_BYTES = 64 * 1024;

/** Most bytes of a script's source the page accepts. The command is JSON, so its escapes (new lines,
 *  tabs, quotes) make it longer; `scriptProblem` measures the whole command against MAX_COMMAND_BYTES too. */
export const MAX_SCRIPT_SOURCE = 60 * 1024;

/** The UTF-8 bytes of a command as `sendCommand` sends it (its JSON text). */
export function commandBytes(c: unknown): number {
  return new TextEncoder().encode(JSON.stringify(c)).length;
}

/** A named point of a saved template (`vox_core::wire::WireAnchor`): `kind` is 0 door, 1 road, 2 corridor, 3 spawn;
 *  `facing` is 0 north, 1 east, 2 south, 3 west; `at` is in the template's own blocks. */
export interface TemplateAnchor {
  name: string;
  kind: number;
  at: [number, number, number];
  facing: number;
}

/** What the page asks the editor to do (`vox-world::editor::bridge::Command`). */
export type Command =
  | { type: "tool"; tool: Tool }
  | { type: "block"; name: string }
  | { type: "prop"; prop: string }
  | { type: "select"; entity: number | null }
  | { type: "create"; component: Component; ref?: number | null }
  | { type: "set"; entity: number; component: Component; expect: number | null; ref?: number | null }
  | { type: "remove"; entity: number; expect: number | null; ref?: number | null }
  | { type: "fly_to"; entity: number }
  | { type: "undo" }
  | { type: "redo" }
  | { type: "build"; node: number }
  | { type: "fill_mode"; mode: FillChoice; from: string | null }
  | { type: "brush"; size: Brush }
  | { type: "slice"; top: number | null }
  | { type: "view"; mode: ViewChoice }
  | { type: "play"; on: boolean }
  | { type: "fill"; ref?: number | null }
  | { type: "copy"; ref?: number | null }
  | { type: "save_template"; name: string; tags?: string[]; ground?: number; anchors?: TemplateAnchor[]; ref?: number | null }
  | { type: "paste_mode"; turn: number; mirror: boolean; air: boolean }
  | { type: "paste"; ref?: number | null }
  | { type: "put_script"; source: string };

/** One entity's change: its new component, or null when it was removed. */
export interface Change {
  entity: number;
  seq: number;
  component: Component | null;
}

/** What the client says a selected node would build: its block count (null when it does not build) and whether that is over the build cap. */
export interface NodePreview {
  node: number;
  blocks: number | null;
  tooBig: boolean;
}

/** What the editor tells the page (`vox-world::editor::bridge::Event`). */
export type Event =
  | { type: "ready"; world: string; palette: string[] }
  | { type: "entities"; changes: Change[] }
  | { type: "selected"; entity: number | null }
  | { type: "refused"; id: number; ref: number | null; why: string; text: string }
  | { type: "done"; ref: number; entity: number; seq: number }
  | { type: "picked"; cell: [number, number, number] }
  | { type: "spot"; at: Vec3; axis: Axis; size: [number, number] }
  | { type: "prop_spot"; prop: string; at: [number, number, number]; yaw: number }
  | { type: "here"; players: string[] }
  /** the link to the world is up (the world said Ready) or down (it dropped or is reconnecting) */
  | { type: "link"; up: boolean }
  /** the selected node's preview: blocks its recipe builds (null: it does not build), and over the cap */
  | { type: "node_preview"; node: number; blocks: number | null; too_big: boolean }
  /** a box fill ended: the page's ref for it (null for an undo or redo), cells written and cells left */
  | { type: "fill_done"; ref: number | null; changed: number; left: number }
  /** a copy ended: the page's ref for it (null when it sent none), the clipboard's size in blocks, and how many of its cells are not air */
  | { type: "copy_done"; ref: number | null; size: [number, number, number]; solid: number }
  | { type: "template_saved"; ref: number | null }
  /** the Box tool's box: its corners, its cell count, and the reason the rules refuse it (null: they allow it) */
  | { type: "box"; min: [number, number, number]; max: [number, number, number]; cells: number; why: string | null; reason?: string | null }
  /** the layer slice is at this top layer, or off (null) */
  | { type: "slice"; top: number | null }
  /** the view's mode, when it changes (V) */
  | { type: "view"; mode: ViewChoice }
  /** play mode, when it changes (P) */
  | { type: "play"; on: boolean }
  /** the Box tool's box is gone: the page drops the box it was told of */
  | { type: "no_box" }
  /** the author's rights: may edit any box, and how many plots they may build in */
  | { type: "rights"; editor: boolean; plots: number }
  /** the undo and redo depths, and what the next undo and the next redo would do to a paid portal:
   *  a new purchase (`buys`), or a Remove that refunds only inside its first minute (`takes_back`) */
  | {
      type: "history";
      undo: number;
      redo: number;
      undo_buys: boolean;
      undo_takes_back: boolean;
      redo_buys: boolean;
      redo_takes_back: boolean;
    }
  /** the world kept the script the page sent, by its hash (32 hex characters) */
  | { type: "script_done"; hash: string }
  /** the world did not keep the script: the reason's name and its sentence */
  | { type: "script_refused"; why: string; message: string };

type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** An object with exactly these keys: none missing, none extra (serde's deny_unknown_fields). Commands. */
function exact(v: unknown, keys: readonly string[]): v is Obj {
  return isObj(v) && Object.keys(v).length === keys.length && keys.every((k) => Object.hasOwn(v, k));
}

/** `exact`, where the keys in `optional` may also be absent (serde's `default`). Commands. */
function exactOr(v: unknown, keys: readonly string[], optional: readonly string[]): v is Obj {
  return (
    isObj(v) &&
    keys.every((k) => Object.hasOwn(v, k)) &&
    Object.keys(v).every((k) => keys.includes(k) || optional.includes(k))
  );
}

/** An object with at least these keys; extra keys are ignored. Events. */
function has(v: unknown, keys: readonly string[]): v is Obj {
  return isObj(v) && keys.every((k) => Object.hasOwn(v, k));
}

const isFloat = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const isU32 = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0 && (v as number) <= 0xffff_ffff;
const isU64 = (v: unknown): v is number => Number.isSafeInteger(v) && (v as number) >= 0;
const isIntVec3 = (v: unknown): v is [number, number, number] =>
  Array.isArray(v) && v.length === 3 && v.every((x) => isI32(x));
const isI32 = (v: unknown): v is number =>
  Number.isInteger(v) && (v as number) >= -0x8000_0000 && (v as number) <= 0x7fff_ffff;
const isI64 = (v: unknown): v is number => Number.isSafeInteger(v);
const isOpt = <T>(v: unknown, ok: (x: unknown) => x is T): v is T | null => v === null || ok(v);
const isStr = (v: unknown): v is string => typeof v === "string";
const isStrs = (v: unknown): v is string[] => Array.isArray(v) && v.every(isStr);
const isU16 = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0 && (v as number) <= 0xffff;

const isVec3 = (v: unknown): v is Vec3 => Array.isArray(v) && v.length === 3 && v.every(isFloat);
/** A prop's version hash on the bridge: 32 hex characters (`Hash::from_hex` on the Rust side). */
const isPropHash = (v: unknown): v is string => typeof v === "string" && /^[0-9a-fA-F]{32}$/.test(v);
const isU8 = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0 && (v as number) <= 0xff;
/** A prop's hash as the bytes the component carries: 16 integers 0 to 255. */
const isPropBytes = (v: unknown): v is number[] => Array.isArray(v) && v.length === 16 && v.every(isU8);
/** A prop's readable text: at most 140 characters, none of them a control character (`text` in entity.rs). */
const isPropText = (v: unknown): v is string =>
  typeof v === "string" && [...v].length <= 140 && !/\p{Cc}/u.test(v);
/** A command's optional `ref`: absent, null or a u32. */
/** A template's name, a tag or an anchor's name: lower-case letters, digits and `_`, 1 to 32 (the server's `name_ok`). */
const isTemplateName = (v: unknown): v is string => typeof v === "string" && /^[a-z0-9_]{1,32}$/.test(v);

const isTemplateAnchor = (v: unknown): v is TemplateAnchor =>
  exact(v, ["name", "kind", "at", "facing"]) &&
  isTemplateName(v.name) &&
  Number.isInteger(v.kind) && (v.kind as number) >= 0 && (v.kind as number) <= 3 &&
  Number.isInteger(v.facing) && (v.facing as number) >= 0 && (v.facing as number) <= 3 &&
  Array.isArray(v.at) && v.at.length === 3 && v.at.every((n) => Number.isInteger(n) && Math.abs(n as number) <= 4096);

const isRef = (v: unknown): boolean => v === undefined || v === null || isU32(v);
const isTool = (v: unknown): v is Tool => ["select", "blocks", "portal", "prop", "node", "box", "paste"].includes(v as string);
const isFillChoice = (v: unknown): v is FillChoice => ["solid", "hollow", "walls", "replace", "clear"].includes(v as string);
const isBrush = (v: unknown): v is Brush => ["block", "m1", "m2", "m4"].includes(v as string);
/** A paste's quarter turns about the vertical axis: 0 to 3 (`PasteMode`'s turn is a u8 the bridge checks). */
const isTurn = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0 && (v as number) <= 3;
/** A clipboard's size on the bridge: three u8 block counts. */
const isCopySize = (v: unknown): v is [number, number, number] => Array.isArray(v) && v.length === 3 && v.every(isU8);
const isViewChoice = (v: unknown): v is ViewChoice => v === "orbit" || v === "plan";
const isAxis = (v: unknown): v is Axis => v === "X" || v === "Z";

/** An externally tagged value: one key, the tag, whose body must have its fields. Commands. */
function tagged(v: unknown): [string, unknown] | null {
  if (!isObj(v)) return null;
  const keys = Object.keys(v);
  return keys.length === 1 ? [keys[0]!, v[keys[0]!]] : null;
}

function isDest(v: unknown): v is Dest {
  const t = tagged(v);
  if (!t) return false;
  const [tag, body] = t;
  switch (tag) {
    case "Here":
      return exact(body, ["arrive"]) && isVec3(body.arrive);
    case "World":
      return exact(body, ["world"]) && isStr(body.world);
    case "Pair":
      return exact(body, ["key"]) && isI64(body.key);
    case "Dungeon":
      return exact(body, ["name", "arrive"]) && isStr(body.name) && isVec3(body.arrive);
    case "Url":
      return exact(body, ["url", "arrive"]) && isStr(body.url) && isVec3(body.arrive);
    default:
      return false;
  }
}

function isPortal(v: unknown): v is Portal {
  return (
    exact(v, ["name", "at", "axis", "size", "yaw", "level", "to", "key"]) &&
    isStr(v.name) &&
    isVec3(v.at) &&
    isAxis(v.axis) &&
    isSize(v.size) &&
    isFloat(v.yaw) &&
    isStr(v.level) &&
    isDest(v.to) &&
    isOpt(v.key, isI64)
  );
}

const isSize = (v: unknown): v is [number, number] => Array.isArray(v) && v.length === 2 && v.every(isFloat);

/** A prop as a command carries it: exactly its fields, in range (the ranges `vox-core` checks). */
function isProp(v: unknown): v is Prop {
  return (
    exact(v, ["prop", "at", "yaw", "variant", "state", "channel", "text", "owner"]) &&
    isPropBytes(v.prop) &&
    isIntVec3(v.at) &&
    isU8(v.yaw) &&
    v.yaw < 24 &&
    isU8(v.variant) &&
    v.variant <= 7 &&
    isU8(v.state) &&
    v.state <= 7 &&
    isOpt(v.channel, isU16) &&
    isOpt(v.text, isPropText) &&
    isOpt(v.owner, isU64)
  );
}

const NODE_KEYS = ["kind", "detail", "at", "size", "parent", "recipe", "seed"] as const;
/** A node's kind: a snake_case word of at most 32 characters (`MAX_KIND`, and the word check). */
const isKindWord = (v: unknown): v is string => isStr(v) && /^[a-z0-9_]+$/.test(v) && v.length <= 32;
/** A node's footprint: three whole sides, each 1 to 64 blocks (`MAX_NODE_SIDE`). */
const isNodeSize = (v: unknown): v is [number, number, number] =>
  Array.isArray(v) && v.length === 3 && v.every((s) => Number.isInteger(s) && s >= 1 && s <= 64);
/** A node's recipe: at most 16 KiB of UTF-8 (`MAX_RECIPE`), with no control character but a line
 *  break or a tab (`vox-core::entity` validate). */
const isNodeRecipe = (v: unknown): v is string =>
  isStr(v) &&
  new TextEncoder().encode(v).length <= 16 * 1024 &&
  !/\p{Cc}/u.test(v.replace(/[\n\t]/g, ""));

/** A node's fields, each checked as the bridge does. The keys are already there. A safe integer
 *  seed is at most 2^53 - 1, the largest `MAX_NODE_SEED`. */
function nodeFieldsOk(v: Obj): v is Obj & Node {
  return (
    isKindWord(v.kind) &&
    isU8(v.detail) &&
    v.detail <= 4 &&
    isIntVec3(v.at) &&
    isNodeSize(v.size) &&
    isOpt(v.parent, isU32) &&
    isOpt(v.recipe, isNodeRecipe) &&
    isU64(v.seed)
  );
}

/** A node as a command carries it: exactly its fields, in range. */
function isNode(v: unknown): v is Node {
  return exact(v, NODE_KEYS) && nodeFieldsOk(v);
}

/** A painted biome's fields, each checked as the bridge does. */
function biomePaintOk(v: Obj): v is Obj & BiomePaint {
  const cell = (n: unknown) => Number.isInteger(n) && Math.abs(n as number) < MAX_PAINT_CELL;
  const side = (n: unknown) => Number.isInteger(n) && (n as number) >= 1 && (n as number) <= MAX_PAINT_SIDE;
  return (
    Array.isArray(v.at) &&
    v.at.length === 2 &&
    v.at.every(cell) &&
    Array.isArray(v.size) &&
    v.size.length === 2 &&
    v.size.every(side) &&
    isStr(v.biome) &&
    (BIOME_IDS as readonly string[]).includes(v.biome)
  );
}

/** A component as a command carries it: exactly one of the kinds, exactly its fields. */
export function isComponent(v: unknown): v is Component {
  const t = tagged(v);
  if (!t) return false;
  const [tag, body] = t;
  switch (tag) {
    case "Portal":
      return isPortal(body);
    case "Spawn":
      return exact(body, ["at", "yaw"]) && isVec3(body.at) && isFloat(body.yaw);
    case "Objective":
      return exact(body, ["name", "at", "radius"]) && isStr(body.name) && isVec3(body.at) && isFloat(body.radius);
    case "Settings":
      return exact(body, ["json"]) && isStr(body.json);
    case "Prop":
      return isProp(body);
    case "Node":
      return isNode(body);
    case "BiomePaint":
      return exact(body, ["at", "size", "biome"]) && biomePaintOk(body);
    case "Trigger":
      return isTrigger(body);
    default:
      return false;
  }
}

/** The tags a destination may have, in the order an event is read: the first present wins. */
const DEST_TAGS = ["Here", "World", "Pair", "Dungeon", "Url"] as const;
/** The tags a component may have, in the order an event is read: the first present wins. */
const COMPONENT_TAGS = ["Portal", "Spawn", "Objective", "Settings", "Prop", "Node", "BiomePaint", "Trigger"] as const;

/** Reads a destination from an event: the first known tag in `DEST_TAGS`, with only its known
 *  fields, or null when there is no known tag or that tag's body is malformed. */
function readDest(v: unknown): Dest | null {
  if (!isObj(v)) return null;
  const tag = DEST_TAGS.find((t) => Object.hasOwn(v, t));
  if (!tag) return null;
  const body = v[tag];
  switch (tag) {
    case "Here":
      return has(body, ["arrive"]) && isVec3(body.arrive) ? { Here: { arrive: body.arrive } } : null;
    case "World":
      return has(body, ["world"]) && isStr(body.world) ? { World: { world: body.world } } : null;
    case "Pair":
      return has(body, ["key"]) && isI64(body.key) ? { Pair: { key: body.key } } : null;
    case "Dungeon":
      return has(body, ["name", "arrive"]) && isStr(body.name) && isVec3(body.arrive)
        ? { Dungeon: { name: body.name, arrive: body.arrive } }
        : null;
    case "Url":
      return has(body, ["url", "arrive"]) && isStr(body.url) && isVec3(body.arrive)
        ? { Url: { url: body.url, arrive: body.arrive } }
        : null;
  }
}

function readPortal(v: unknown): Portal | null {
  if (!has(v, ["name", "at", "axis", "size", "yaw", "level", "to", "key"])) return null;
  if (!isStr(v.name) || !isVec3(v.at) || !isAxis(v.axis) || !isSize(v.size) || !isFloat(v.yaw)) return null;
  if (!isStr(v.level) || !isOpt(v.key, isI64)) return null;
  const to = readDest(v.to);
  if (!to) return null;
  return { name: v.name, at: v.at, axis: v.axis, size: v.size, yaw: v.yaw, level: v.level, to, key: v.key };
}

/** Reads a component from an event: the first known tag in `COMPONENT_TAGS`, with only its known
 *  fields, or null when there is no known tag or that tag's body is malformed. */
export function readComponent(v: unknown): Component | null {
  if (!isObj(v)) return null;
  const tag = COMPONENT_TAGS.find((t) => Object.hasOwn(v, t));
  if (!tag) return null;
  const body = v[tag];
  switch (tag) {
    case "Portal": {
      const portal = readPortal(body);
      return portal ? { Portal: portal } : null;
    }
    case "Spawn":
      return has(body, ["at", "yaw"]) && isVec3(body.at) && isFloat(body.yaw)
        ? { Spawn: { at: body.at, yaw: body.yaw } }
        : null;
    case "Objective":
      return has(body, ["name", "at", "radius"]) && isStr(body.name) && isVec3(body.at) && isFloat(body.radius)
        ? { Objective: { name: body.name, at: body.at, radius: body.radius } }
        : null;
    case "Settings":
      return has(body, ["json"]) && isStr(body.json) ? { Settings: { json: body.json } } : null;
    case "Prop":
      return readProp(body);
    case "Node": {
      const node = readNode(body);
      return node ? { Node: node } : null;
    }
    case "BiomePaint":
      return has(body, ["at", "size", "biome"]) && biomePaintOk(body)
        ? { BiomePaint: { at: [body.at[0], body.at[1]], size: [body.size[0], body.size[1]], biome: body.biome } }
        : null;
    case "Trigger": {
      const trigger = readTrigger(body);
      return trigger ? { Trigger: trigger } : null;
    }
  }
}

/** Reads a node from an event, or null when a field is missing or out of range. Its fields are
 *  kept as the bridge sent them (the parent is the server's, the page only shows it). */
function readNode(v: unknown): Node | null {
  if (!has(v, NODE_KEYS) || !nodeFieldsOk(v)) return null;
  return { kind: v.kind, detail: v.detail, at: v.at, size: v.size, parent: v.parent, recipe: v.recipe, seed: v.seed };
}

/** Reads a prop from an event, or null when a field is missing or out of range. An owner that is
 *  not a safe integer is read as null: it is server-owned and the page only sends it back. */
function readProp(v: unknown): Component | null {
  if (!has(v, ["prop", "at", "yaw", "variant", "state", "channel", "text", "owner"])) return null;
  if (!isPropBytes(v.prop) || !isIntVec3(v.at) || !isU8(v.yaw) || v.yaw >= 24) return null;
  if (!isU8(v.variant) || v.variant > 7 || !isU8(v.state) || v.state > 7) return null;
  if (!isOpt(v.channel, isU16) || !isOpt(v.text, isPropText)) return null;
  const owner = isU64(v.owner) ? v.owner : null;
  return {
    Prop: {
      prop: v.prop,
      at: v.at,
      yaw: v.yaw,
      variant: v.variant,
      state: v.state,
      channel: v.channel,
      text: v.text,
      owner,
    },
  };
}

/** Whether a value is a command the bridge defines, field by field. */
export function isCommand(v: unknown): v is Command {
  if (!isObj(v)) return false;
  switch (v.type) {
    case "tool":
      return exact(v, ["type", "tool"]) && isTool(v.tool);
    case "block":
      return exact(v, ["type", "name"]) && isStr(v.name);
    case "prop":
      return exact(v, ["type", "prop"]) && isPropHash(v.prop);
    case "select":
      return exact(v, ["type", "entity"]) && isOpt(v.entity, isU32);
    case "create":
      return exactOr(v, ["type", "component"], ["ref"]) && isComponent(v.component) && isRef(v.ref);
    case "set":
      return (
        exactOr(v, ["type", "entity", "component", "expect"], ["ref"]) &&
        isU32(v.entity) &&
        isComponent(v.component) &&
        isOpt(v.expect, isU64) &&
        isRef(v.ref)
      );
    case "remove":
      return (
        exactOr(v, ["type", "entity", "expect"], ["ref"]) && isU32(v.entity) && isOpt(v.expect, isU64) && isRef(v.ref)
      );
    case "fly_to":
      return exact(v, ["type", "entity"]) && isU32(v.entity);
    case "undo":
    case "redo":
      return exact(v, ["type"]);
    case "build":
      return exact(v, ["type", "node"]) && isU32(v.node);
    case "fill_mode":
      return exact(v, ["type", "mode", "from"]) && isFillChoice(v.mode) && isOpt(v.from, isStr);
    case "brush":
      return exact(v, ["type", "size"]) && isBrush(v.size);
    case "slice":
      return exact(v, ["type", "top"]) && isOpt(v.top, isI32);
    case "view":
      return exact(v, ["type", "mode"]) && isViewChoice(v.mode);
    case "play":
      return exact(v, ["type", "on"]) && typeof v.on === "boolean";
    case "fill":
      return exactOr(v, ["type"], ["ref"]) && isRef(v.ref);
    case "copy":
      return exactOr(v, ["type"], ["ref"]) && isRef(v.ref);
    case "save_template":
      return (
        exactOr(v, ["type", "name"], ["tags", "ground", "anchors", "ref"]) &&
        isTemplateName(v.name) &&
        (v.tags === undefined || (Array.isArray(v.tags) && v.tags.length <= 8 && v.tags.every(isTemplateName))) &&
        (v.ground === undefined || (Number.isInteger(v.ground) && (v.ground as number) >= 0 && (v.ground as number) <= 3)) &&
        (v.anchors === undefined || (Array.isArray(v.anchors) && v.anchors.length <= 32 && v.anchors.every(isTemplateAnchor))) &&
        isRef(v.ref)
      );
    case "paste_mode":
      return (
        exact(v, ["type", "turn", "mirror", "air"]) &&
        isTurn(v.turn) &&
        typeof v.mirror === "boolean" &&
        typeof v.air === "boolean"
      );
    case "paste":
      return exactOr(v, ["type"], ["ref"]) && isRef(v.ref);
    case "put_script":
      return (
        exact(v, ["type", "source"]) &&
        isStr(v.source) &&
        new TextEncoder().encode(v.source).length <= MAX_SCRIPT_SOURCE &&
        commandBytes(v) <= MAX_COMMAND_BYTES
      );
    default:
      return false;
  }
}

/** Reads one change of an entities batch, normalised, or null when it is malformed or its
 *  component has no kind this page knows (so the batch filters it out and keeps the others). */
function readChange(v: unknown): Change | null {
  if (!has(v, ["entity", "seq", "component"]) || !isU32(v.entity) || !isU64(v.seq)) return null;
  if (v.component === null) return { entity: v.entity, seq: v.seq, component: null };
  const component = readComponent(v.component);
  return component ? { entity: v.entity, seq: v.seq, component } : null;
}

/** Reads one event the client sent, or null when it isn't one the bridge defines. Lenient and
 *  normalising: the result holds only the known fields, a component or destination keeps only its
 *  first known tag, and an entities batch keeps its well-formed changes and drops the rest. */
export function readEvent(v: unknown): Event | null {
  if (!isObj(v)) return null;
  switch (v.type) {
    case "ready":
      return has(v, ["world", "palette"]) && isStr(v.world) && isStrs(v.palette)
        ? { type: "ready", world: v.world, palette: v.palette }
        : null;
    case "entities": {
      if (!has(v, ["changes"]) || !Array.isArray(v.changes)) return null;
      const changes = v.changes.map(readChange).filter((c): c is Change => c !== null);
      return { type: "entities", changes };
    }
    case "selected":
      return has(v, ["entity"]) && isOpt(v.entity, isU32) ? { type: "selected", entity: v.entity } : null;
    case "refused":
      // `ref` is null (or absent) when the command had none
      return has(v, ["id", "why", "text"]) && isU32(v.id) && isStr(v.why) && isStr(v.text) && isRef(v.ref)
        ? { type: "refused", id: v.id, ref: (v.ref as number | null | undefined) ?? null, why: v.why, text: v.text }
        : null;
    case "done":
      return has(v, ["ref", "entity", "seq"]) && isU32(v.ref) && isU32(v.entity) && isU64(v.seq)
        ? { type: "done", ref: v.ref, entity: v.entity, seq: v.seq }
        : null;
    case "picked":
      return has(v, ["cell"]) && Array.isArray(v.cell) && v.cell.length === 3 && v.cell.every(isI32)
        ? { type: "picked", cell: v.cell as [number, number, number] }
        : null;
    case "spot":
      return has(v, ["at", "axis", "size"]) && isVec3(v.at) && isAxis(v.axis) && isSize(v.size)
        ? { type: "spot", at: v.at, axis: v.axis, size: v.size }
        : null;
    case "prop_spot":
      return has(v, ["prop", "at", "yaw"]) && isPropHash(v.prop) && isIntVec3(v.at) && isU8(v.yaw)
        ? { type: "prop_spot", prop: v.prop, at: v.at, yaw: v.yaw }
        : null;
    case "here":
      return has(v, ["players"]) && isStrs(v.players) ? { type: "here", players: v.players } : null;
    case "link":
      return has(v, ["up"]) && typeof v.up === "boolean" ? { type: "link", up: v.up } : null;
    case "node_preview":
      return has(v, ["node", "blocks", "too_big"]) && isU32(v.node) && isOpt(v.blocks, isU32) && typeof v.too_big === "boolean"
        ? { type: "node_preview", node: v.node, blocks: v.blocks, too_big: v.too_big }
        : null;
    case "fill_done":
      return has(v, ["ref", "changed", "left"]) && isOpt(v.ref, isU32) && isU32(v.changed) && isU32(v.left)
        ? { type: "fill_done", ref: v.ref, changed: v.changed, left: v.left }
        : null;
    case "template_saved":
      return has(v, ["ref"]) && isOpt(v.ref, isU32) ? { type: "template_saved", ref: v.ref } : null;
    case "copy_done":
      return has(v, ["ref", "size", "solid"]) && isOpt(v.ref, isU32) && isCopySize(v.size) && isU32(v.solid)
        ? { type: "copy_done", ref: v.ref, size: v.size, solid: v.solid }
        : null;
    case "box":
      return has(v, ["min", "max", "cells", "why", "reason"]) &&
        isIntVec3(v.min) &&
        isIntVec3(v.max) &&
        isU32(v.cells) &&
        isOpt(v.why, isStr) && isOpt(v.reason, isStr)
        ? { type: "box", min: v.min, max: v.max, cells: v.cells, why: v.why, reason: v.reason }
        : null;
    case "slice":
      return has(v, ["top"]) && isOpt(v.top, isI32) ? { type: "slice", top: v.top } : null;
    case "view":
      return has(v, ["mode"]) && isViewChoice(v.mode) ? { type: "view", mode: v.mode } : null;
    case "play":
      return has(v, ["on"]) && typeof v.on === "boolean" ? { type: "play", on: v.on } : null;
    case "no_box":
      return { type: "no_box" };
    case "rights":
      return has(v, ["editor", "plots"]) && typeof v.editor === "boolean" && isU32(v.plots)
        ? { type: "rights", editor: v.editor, plots: v.plots }
        : null;
    case "history":
      return has(v, ["undo", "redo", "undo_buys", "undo_takes_back", "redo_buys", "redo_takes_back"]) &&
        isU32(v.undo) &&
        isU32(v.redo) &&
        typeof v.undo_buys === "boolean" &&
        typeof v.undo_takes_back === "boolean" &&
        typeof v.redo_buys === "boolean" &&
        typeof v.redo_takes_back === "boolean"
        ? {
            type: "history",
            undo: v.undo,
            redo: v.redo,
            undo_buys: v.undo_buys,
            undo_takes_back: v.undo_takes_back,
            redo_buys: v.redo_buys,
            redo_takes_back: v.redo_takes_back,
          }
        : null;
    case "script_done":
      return has(v, ["hash"]) && isPropHash(v.hash) ? { type: "script_done", hash: v.hash } : null;
    case "script_refused":
      return has(v, ["why", "message"]) && isStr(v.why) && isStr(v.message)
        ? { type: "script_refused", why: v.why, message: v.message }
        : null;
    default:
      return null;
  }
}

/** Whether a value is an event the bridge defines (lenient and normalising, as `readEvent`). */
export function isEvent(v: unknown): v is Event {
  return readEvent(v) !== null;
}

/** Sends one command to the running client. Throws when the editor isn't running. */
export function sendCommand(c: Command): void {
  editorCommand(JSON.stringify(c));
}

/** Installs the handler for the client's events and returns a disposer. The disposer clears
 *  `window.vox_editor` only if it is still this handler, so a later `onEvent` is not undone.
 *  Anything that isn't a known event is ignored. */
export function onEvent(handler: (e: Event) => void): () => void {
  const receive = (json: string): void => {
    let v: unknown;
    try {
      v = JSON.parse(json);
    } catch {
      return;
    }
    const e = readEvent(v);
    if (e) handler(e);
  };
  window.vox_editor = receive;
  return () => {
    if (window.vox_editor === receive) delete window.vox_editor;
  };
}
