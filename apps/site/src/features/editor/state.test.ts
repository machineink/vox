// Tests for the editor page's entity picture: changes apply by seq, a removal leaves a
// tombstone, and a new world (`ready`) starts from nothing.

import { describe, expect, test } from "bun:test";
import type { Change, Component, Prop } from "../../game/editor";
import type { Dest, Event, Portal } from "../../game/editor";
import { isCommand, readEvent } from "../../game/editor";
import {
  confirmTextFor,
  followState,
  historyButtons,
  historyNone,
  historyOf,
  nobody,
  playerNames,
  presenceOf,
  sameValue,
  shownName,
  stepAction,
} from "./state";
import {
  BLOCK_M,
  boxSize,
  brushCommand,
  copyCommand,
  saveTemplateCommand,
  tagsOf,
  templateFormProblem,
  fillCommand,
  fillModeCommand,
  pasteCommand,
  pasteModeCommand,
  playCommand,
  sliceCommand,
  startTools,
  toolStateOf,
  turnedSize,
  viewCommand,
} from "./state";
import type { Node, Trigger } from "../../game/editor";
import { biomeFormOf, biomeName, biomePaintOf, newBiomeFormOf, newNodeFormOf, nodeFormOf, nodeOf, recipeProblem } from "./state";
import type { Item } from "../../api/types";
import {
  applyChanges,
  cleared,
  createPortal,
  destFormOf,
  destKinds,
  destOf,
  type Edits,
  newPortalForm,
  numberOf,
  type PortalForm,
  portalKeys,
  portalOf,
  reloaded,
  refusalLine,
  rightsFor,
  refuseEdit,
  removePortal,
  resendEdit,
  retryCommand,
  sentEdit,
  settleEdit,
  setPortal,
  dropEdit,
  sortedRows,
  possibleEdges,
  withEdge,
  settingsOf,
  settingsFormOf,
  settingsJsonOf,
  atlasOf,
  spawnFormOf,
  spawnOf,
  objectiveFormOf,
  objectiveOf,
  filterCatalogue,
  readCatalogue,
  type PropEntry,
  type PropSpot,
  labelOf,
  type Row,
  newPropAt,
  propBytes,
  propFormOf,
  propHex,
  propNameOf,
  propOf,
  rowOfKind,
  MAX_SETTINGS_BYTES,
  MAX_RADIUS,
  type Entities,
  type Json,
  type SettingsForm,
} from "./state";

const spawn = (x: number): Component => ({ Spawn: { at: [x, 0, 0], yaw: 0 } });
const set = (entity: number, seq: number, x = 0): Change => ({ entity, seq, component: spawn(x) });
const gone = (entity: number, seq: number): Change => ({ entity, seq, component: null });

describe("applyChanges", () => {
  test("a newer change replaces the row, an older one is dropped", () => {
    let e = applyChanges(cleared(), [set(1, 5, 10)]);
    e = applyChanges(e, [set(1, 3, 99)]);
    expect(e.rows.get(1)?.seq).toBe(5);
    expect(e.rows.get(1)?.component).toEqual(spawn(10));
    e = applyChanges(e, [set(1, 7, 20)]);
    expect(e.rows.get(1)?.seq).toBe(7);
  });

  test("a removal drops the row and a stale change after it does not bring it back", () => {
    let e = applyChanges(cleared(), [set(2, 4)]);
    e = applyChanges(e, [gone(2, 6)]);
    expect(e.rows.has(2)).toBe(false);
    expect(e.gone.get(2)).toBe(6);
    e = applyChanges(e, [set(2, 5)]);
    expect(e.rows.has(2)).toBe(false);
    e = applyChanges(e, [gone(2, 6)]);
    expect(e.gone.get(2)).toBe(6);
  });

  test("a change newer than the removal creates the entity again and clears its tombstone", () => {
    let e = applyChanges(cleared(), [gone(3, 2)]);
    e = applyChanges(e, [set(3, 9, 4)]);
    expect(e.rows.get(3)?.seq).toBe(9);
    expect(e.gone.has(3)).toBe(false);
  });

  test("a stale removal does not remove a newer row", () => {
    let e = applyChanges(cleared(), [set(4, 8)]);
    e = applyChanges(e, [gone(4, 3)]);
    expect(e.rows.has(4)).toBe(true);
    expect(e.gone.has(4)).toBe(false);
  });
});

describe("ready", () => {
  test("cleared() forgets rows and tombstones, so a new world's entities apply from any seq", () => {
    let e = applyChanges(cleared(), [set(1, 50), gone(2, 50)]);
    e = cleared();
    expect(e.rows.size).toBe(0);
    expect(e.gone.size).toBe(0);
    e = applyChanges(e, [set(2, 1, 7)]);
    expect(e.rows.get(2)?.seq).toBe(1);
  });
});

describe("sortedRows", () => {
  test("orders by kind, then by id", () => {
    const e = applyChanges(cleared(), [
      { entity: 9, seq: 1, component: { Settings: { json: "{}" } } },
      set(5, 1),
      { entity: 2, seq: 1, component: { Objective: { name: "o", at: [0, 0, 0], radius: 2 } } },
    ]);
    expect(sortedRows(e).map((r) => r.entity)).toEqual([2, 5, 9]);
  });
});

// Portal forms and edits in flight: the destination choices by mode, the commands a form sends
// (checked against the bridge's own guards), refs matched to their answers, and a retry.


const portal = (over: Partial<Portal> = {}): Portal => ({
  name: "home",
  at: [12, 0, -4],
  axis: "Z",
  size: [8, 16],
  yaw: 0,
  level: "yard",
  to: { World: { world: "void" } },
  key: null,
  ...over,
});

describe("destination choices", () => {
  test("Basic offers a world and one of your portals; Advanced adds here, url and dungeon", () => {
    expect(destKinds(false, "World")).toEqual(["World", "Pair"]);
    expect(destKinds(true, "World")).toEqual(["World", "Pair", "Here", "Url", "Dungeon"]);
  });

  test("an existing doorway's kind is still offered when the mode lacks it", () => {
    expect(destKinds(false, "Url")).toEqual(["World", "Pair", "Url"]);
  });

  test("each kind round-trips through its form, and a form's own fields are checked", () => {
    const dests: Dest[] = [
      { World: { world: "void" } },
      { Pair: { key: 42 } },
      { Here: { arrive: [1, 2, 3] } },
      { Url: { url: ":7781", arrive: [0, 0, 0] } },
      { Dungeon: { name: "crypt", arrive: [4, 5, 6] } },
    ];
    for (const d of dests) {
      const back = destOf(destFormOf(d, [0, 0, 0]));
      expect(back).toEqual({ ok: true, value: d });
    }
    expect(destOf(destFormOf({ World: { world: "" } }, [0, 0, 0])).ok).toBe(false);
    expect(destOf({ ...destFormOf({ Pair: { key: 1 } }, [0, 0, 0]), key: "" }).ok).toBe(false);
    expect(destOf({ ...destFormOf({ Url: { url: "x", arrive: [0, 0, 0] } }, [0, 0, 0]), url: "  " }).ok).toBe(false);
  });
});

describe("rights on a portal", () => {
  test("a player's portal is read-only to an Advanced editor", () => {
    expect(rightsFor(true, true)).toEqual({ editable: false, nameEditable: false });
  });

  test("a player's name is locked for a Basic builder, the rest is theirs to move", () => {
    expect(rightsFor(false, true)).toEqual({ editable: true, nameEditable: false });
    expect(rightsFor(true, false)).toEqual({ editable: true, nameEditable: true });
  });

  test("a level's portal is read-only to a Basic builder (the server refuses it), not to Advanced", () => {
    expect(rightsFor(false, false)).toEqual({ editable: false, nameEditable: false });
  });
});

describe("numbers and portal forms", () => {
  test("numberOf takes finite numbers only", () => {
    expect(numberOf(" 3.5 ")).toBe(3.5);
    expect(numberOf("")).toBeNull();
    expect(numberOf("abc")).toBeNull();
    expect(numberOf("Infinity")).toBeNull();
  });

  test("a portal is built from its form with the level and key it was given", () => {
    const form = { ...newPortalForm({ at: [1, 2, 3], axis: "X", size: [4, 6] }), name: " gate " };
    const built = portalOf({ ...form, dest: { ...form.dest, kind: "World", world: "void" } }, { level: "yard", key: null }, true);
    expect(built).toEqual({
      ok: true,
      value: {
        name: "gate",
        at: [1, 2, 3],
        axis: "X",
        size: [4, 6],
        yaw: 0,
        level: "yard",
        to: { World: { world: "void" } },
        key: null,
      },
    });
  });

  test("a form with a missing name, a non-finite number or a turn that isn't a quarter is refused", () => {
    const base = newPortalForm({ at: [0, 0, 0], axis: "Z", size: [4, 6] });
    const world = { ...base.dest, kind: "World" as const, world: "void" };
    expect(portalOf({ ...base, name: "", dest: world }, { level: "yard", key: null }, true).ok).toBe(false);
    expect(portalOf({ ...base, name: "a", at: ["1", "Infinity", "0"], dest: world }, { level: "yard", key: null }, true).ok).toBe(false);
    expect(portalOf({ ...base, name: "a", yaw: "45", dest: world }, { level: "yard", key: null }, true).ok).toBe(false);
  });

  test("a portal's own turn, when it is not a quarter turn, is kept by Apply; a non-finite one is still refused", () => {
    const base = newPortalForm({ at: [0, 0, 0], axis: "Z", size: [4, 6] });
    const world = { ...base.dest, kind: "World" as const, world: "void" };
    const here = { level: "yard", key: null, yaw: 45 };
    const kept = portalOf({ ...base, name: "a", yaw: "45", dest: world }, here, true);
    expect(kept.ok && kept.value.yaw).toBe(45);
    expect(portalOf({ ...base, name: "a", yaw: "Infinity", dest: world }, here, true).ok).toBe(false);
    expect(portalOf({ ...base, name: "a", yaw: "90", dest: world }, here, true).ok).toBe(true);
    expect(portalOf({ ...base, name: "a", yaw: "60", dest: world }, here, true).ok).toBe(false);
  });

  test("a create and a set are commands the bridge accepts, with their ref and expect", () => {
    const p = portal();
    const create = createPortal(p, 3);
    expect(create).toEqual({ type: "create", component: { Portal: p }, ref: 3 });
    expect(isCommand(create)).toBe(true);
    const set = setPortal(7, p, 5, 4);
    expect(set).toEqual({ type: "set", entity: 7, component: { Portal: p }, expect: 5, ref: 4 });
    expect(isCommand(set)).toBe(true);
    const remove = removePortal(7, 5, 6);
    expect(remove).toEqual({ type: "remove", entity: 7, expect: 5, ref: 6 });
    expect(isCommand(remove)).toBe(true);
  });
});

describe("portal keys to pair with", () => {
  const key = (ref: number | undefined, kind: Item["kind"] = "key"): Item => ({
    id: `i${ref}`,
    kind,
    name: `Portal to ${ref}`,
    world: "yard",
    world_name: "The Yard",
    ref,
    detail: {},
  });

  test("lists the player's keys, leaving out this portal's own", () => {
    const items = [key(10), key(11), key(undefined), key(12, "coin")];
    expect(portalKeys(items, 11).map((k) => k.key)).toEqual([10]);
    expect(portalKeys(items, null).map((k) => k.key)).toEqual([10, 11]);
  });
});

describe("edits in flight", () => {
  const cmd = (ref: number) => removePortal(1, 1, ref);

  test("a done takes out its own edit and leaves the others", () => {
    let e: Edits = new Map();
    e = sentEdit(e, 1, cmd(1));
    e = sentEdit(e, 2, cmd(2));
    const done: Event = { type: "done", ref: 2, entity: 1, seq: 4 };
    e = settleEdit(e, done);
    expect([...e.keys()]).toEqual([1]);
  });

  test("a refusal keeps its edit with the reason, and a refusal with no ref leaves edits alone", () => {
    let e: Edits = sentEdit(new Map(), 3, cmd(3));
    e = settleEdit(e, { type: "refused", id: 1, ref: 3, why: "Changed", text: "It changed since you looked." });
    expect(e.get(3)?.status).toBe("refused");
    expect(e.get(3)?.text).toBe("It changed since you looked.");
    const same = settleEdit(e, { type: "refused", id: 2, ref: null, why: "Invalid", text: "bad" });
    expect(same).toBe(e);
    expect(settleEdit(e, { type: "done", ref: 99, entity: 1, seq: 1 })).toBe(e);
  });

  test("only an edit refused as Unavailable is retried, with the same command and ref", () => {
    const c = setPortal(2, portal(), 8, 5);
    let e: Edits = sentEdit(new Map(), 5, c);
    e = settleEdit(e, { type: "refused", id: 1, ref: 5, why: "Unavailable", text: "not available right now" });
    const again = retryCommand(e, 5);
    expect(again).toEqual(c);
    expect(again && "ref" in again && again.ref).toBe(5);
    e = resendEdit(e, 5);
    expect(e.get(5)?.status).toBe("sent");
    expect(retryCommand(e, 5)).toBeUndefined();

    const changed = refuseEdit(sentEdit(new Map(), 6, c), 6, "Changed", "changed");
    expect(retryCommand(changed, 6)).toBeUndefined();
  });

  test("letting go of an edit removes it", () => {
    const e = dropEdit(sentEdit(new Map(), 9, cmd(9)), 9);
    expect(e.size).toBe(0);
  });
});

describe("reload after a Changed refusal", () => {
  test("a reload takes the portal as it now is, and the seq the entity now has", () => {
    const moved = { ...portal(), name: "moved on" };
    const r = reloaded(moved, 7);
    expect(r.expect).toBe(7);
    expect(r.form.name).toBe("moved on");
    // an edit built after the reload expects the reloaded seq
    expect(setPortal(1, moved, r.expect, 2)).toMatchObject({ expect: 7 });
  });

  test("a Changed refusal shows the reload line; any other shows the client's text", () => {
    const changed = refuseEdit(sentEdit(new Map(), 6, removePortal(1, 5, 6)), 6, "Changed", "that changed since you looked");
    expect(refusalLine(changed.get(6)!)).toBe("Changed by someone else — reload to see it.");
    const other = refuseEdit(sentEdit(new Map(), 7, removePortal(1, 5, 7)), 7, "Invalid", "bad name");
    expect(refusalLine(other.get(7)!)).toBe("bad name");
  });
});

describe("bounds checked before sending", () => {
  const base = newPortalForm({ at: [0, 0, 0], axis: "Z", size: [4, 6] });
  const world = { ...base.dest, kind: "World" as const, world: "void" };
  const built = (over: Partial<PortalForm>, advanced: boolean) =>
    portalOf({ ...base, name: "gate", dest: world, ...over }, { level: "yard", key: null }, advanced).ok;

  test("in Basic a size is 8 to 16 wide and 12 to 32 tall (blocks); Advanced leaves it to the world", () => {
    expect(built({ size: ["8", "12"] }, false)).toBe(true);
    expect(built({ size: ["16", "32"] }, false)).toBe(true);
    expect(built({ size: ["7", "12"] }, false)).toBe(false);
    expect(built({ size: ["17", "12"] }, false)).toBe(false);
    expect(built({ size: ["8", "11"] }, false)).toBe(false);
    expect(built({ size: ["8", "33"] }, false)).toBe(false);
    expect(built({ size: ["7", "12"] }, true)).toBe(true);
  });

  test("a name is 1 to 32 characters", () => {
    expect(built({ name: "a".repeat(32) }, true)).toBe(true);
    expect(built({ name: "a".repeat(33) }, true)).toBe(false);
    expect(built({ name: "é".repeat(32) }, true)).toBe(true);
    expect(built({ name: "   " }, true)).toBe(false);
  });

  test("a dungeon's name is 1 to 64 of a-z, 0-9, _ and -", () => {
    const dungeon = (name: string) =>
      destOf({ ...destFormOf({ Dungeon: { name: "x", arrive: [0, 0, 0] } }, [0, 0, 0]), dungeon: name }).ok;
    expect(dungeon("crypt_2-b")).toBe(true);
    expect(dungeon("a".repeat(64))).toBe(true);
    expect(dungeon("a".repeat(65))).toBe(false);
    expect(dungeon("Crypt")).toBe(false);
    expect(dungeon("cr ypt")).toBe(false);
    expect(dungeon("  ")).toBe(false);
  });
});

describe("atlas edges", () => {
  test("a tile has the edges whose next tile is on the map", () => {
    expect(possibleEdges([0, 0], [2, 2])).toEqual(["east", "south"]);
    expect(possibleEdges([1, 1], [3, 3])).toEqual(["east", "west", "south", "north"]);
    expect(possibleEdges([1, 0], [2, 1])).toEqual(["west"]);
    expect(possibleEdges([0, 0], [1, 1])).toEqual([]);
  });

  test("opening and closing keeps the order east, west, south, north", () => {
    const all = ["east", "west", "south", "north"] as const;
    expect(withEdge([], "south", true, all)).toEqual(["south"]);
    expect(withEdge(["south"], "east", true, all)).toEqual(["east", "south"]);
    expect(withEdge(["east", "south"], "east", false, all)).toEqual(["south"]);
    expect(withEdge(["up", "east"], "south", true, all)).toEqual(["east", "south", "up"]);
  });

  test("an edge the tile cannot have is never opened", () => {
    expect(withEdge([], "west", true, ["east", "south"])).toEqual([]);
  });

  test("the atlas of a settings object is its tile and size, or nothing", () => {
    expect(atlasOf({ atlas: { tile: [1, 2], size: [4, 4], edges: [] } })).toEqual({ tile: [1, 2], size: [4, 4] });
    expect(atlasOf({ atlas: { tile: [1], size: [4, 4] } })).toBeNull();
    expect(atlasOf({ sky: "void" })).toBeNull();
  });
});

describe("world settings", () => {
  const base: Json = {
    sky: "void",
    time: 12,
    clouds: 0.45,
    relief: { amount: 1, seed: 7 },
    hotbar: ["pearl", "lumen"],
    portals: [{ name: "yard", at: [0, 0, 0] }],
    cameras: [{ yaw: 0 }],
    floor: 2,
    unknown: { kept: true },
  };

  test("a form edits a copy: keys it does not show come back as they were", () => {
    const form = settingsFormOf(base);
    const out = settingsJsonOf(base, { ...form, time: "6" });
    expect(out.ok).toBe(true);
    if (!out.ok) return;
    const json = JSON.parse(out.value);
    expect(json.time).toBe(6);
    expect(json.portals).toEqual(base.portals);
    expect(json.cameras).toEqual(base.cameras);
    expect(json.floor).toBe(2);
    expect(json.unknown).toEqual({ kept: true });
    expect(json.relief).toEqual({ amount: 1, seed: 7 });
  });

  test("an empty field leaves its key out, and an unset weather is left out", () => {
    const form = settingsFormOf(base);
    const out = settingsJsonOf(base, { ...form, sky: " ", clouds: "", relief: "" });
    expect(out.ok).toBe(true);
    if (!out.ok) return;
    const json = JSON.parse(out.value);
    expect("sky" in json).toBe(false);
    expect("clouds" in json).toBe(false);
    expect(json.relief).toEqual({ seed: 7 });
    expect("weather" in json).toBe(false);
  });

  test("numbers out of range or not finite are refused", () => {
    const form = settingsFormOf(base);
    const refused = (f: Partial<SettingsForm>) => !settingsJsonOf(base, { ...form, ...f }).ok;
    expect(refused({ time: "25" })).toBe(true);
    expect(refused({ time: "-1" })).toBe(true);
    expect(refused({ time: "Infinity" })).toBe(true);
    expect(refused({ time: "noon" })).toBe(true);
    expect(refused({ clouds: "1.5" })).toBe(true);
    expect(refused({ relief: "2" })).toBe(true);
    expect(refused({ time: "24" })).toBe(false);
  });

  test("stored edges are kept once, and kept as they are when the tile is unknown", () => {
    const tiled = { atlas: { tile: [0, 0], size: [2, 2], edges: ["east", "east", "south"] } };
    expect(settingsFormOf(tiled).edges).toEqual(["east", "south"]);
    const untiled = { atlas: { edges: ["east", "north"] } };
    expect(settingsFormOf(untiled).edges).toEqual(["east", "north"]);
  });

  test("a custom weather is a JSON object, and a preset is a string", () => {
    const form = settingsFormOf(base);
    expect(settingsJsonOf(base, { ...form, weather: "custom", weatherJson: "[1]" }).ok).toBe(false);
    expect(settingsJsonOf(base, { ...form, weather: "custom", weatherJson: "nope" }).ok).toBe(false);
    const custom = settingsJsonOf(base, { ...form, weather: "custom", weatherJson: '{"kind":"snow"}' });
    expect(custom.ok && JSON.parse(custom.value).weather).toEqual({ kind: "snow" });
    const preset = settingsJsonOf(base, { ...form, weather: "luminous" });
    expect(preset.ok && JSON.parse(preset.value).weather).toBe("luminous");
  });

  test("water is an object with three colour numbers, a swell and an opacity; off removes it", () => {
    const withWater: Json = { ...base, water: { colour: [0.1, 0.2, 0.3], swell: 1, opacity: 0.5, extra: 1 } };
    const form = settingsFormOf(withWater);
    expect(form.water).toEqual({ colour: ["0.1", "0.2", "0.3"], swell: "1", opacity: "0.5" });
    const out = settingsJsonOf(withWater, { ...form, water: { colour: ["0", "0.5", "1"], swell: "3", opacity: "0" } });
    expect(out.ok && JSON.parse(out.value).water).toEqual({ colour: [0, 0.5, 1], swell: 3, opacity: 0, extra: 1 });
    expect(settingsJsonOf(withWater, { ...form, water: { colour: ["0", "0", "2"], swell: "1", opacity: "1" } }).ok).toBe(false);
    expect(settingsJsonOf(withWater, { ...form, water: { colour: ["0", "0", "0"], swell: "4", opacity: "1" } }).ok).toBe(false);
    expect(settingsJsonOf(withWater, { ...form, water: { colour: ["0", "0", "0"], swell: "1", opacity: "" } }).ok).toBe(false);
    const off = settingsJsonOf(withWater, { ...form, water: null });
    expect(off.ok && "water" in JSON.parse(off.value)).toBe(false);
  });

  test("the hotbar holds nine blocks at most, and an empty one is left out", () => {
    const form = settingsFormOf(base);
    expect(settingsJsonOf(base, { ...form, hotbar: Array(10).fill("stone") }).ok).toBe(false);
    const nine = settingsJsonOf(base, { ...form, hotbar: Array(9).fill("stone") });
    expect(nine.ok && JSON.parse(nine.value).hotbar).toEqual(Array(9).fill("stone"));
    const none = settingsJsonOf(base, { ...form, hotbar: [] });
    expect(none.ok && "hotbar" in JSON.parse(none.value)).toBe(false);
  });

  test("on an atlas tile, the edges written are the ones the form has, in order", () => {
    const tile: Json = { sky: "earth", atlas: { name: "a", tile: [0, 0], size: [2, 2], edges: ["east"] } };
    const form = settingsFormOf(tile);
    expect(form.edges).toEqual(["east"]);
    const possible = possibleEdges([0, 0], [2, 2]);
    const opened = withEdge(form.edges, "south", true, possible);
    const out = settingsJsonOf(tile, { ...form, edges: opened });
    expect(out.ok && JSON.parse(out.value).atlas).toEqual({ name: "a", tile: [0, 0], size: [2, 2], edges: ["east", "south"] });
  });

  test("the settings text is at most MAX_SETTINGS_BYTES", () => {
    const out = settingsJsonOf(base, { ...settingsFormOf(base), sky: "x".repeat(MAX_SETTINGS_BYTES) });
    expect(out.ok).toBe(false);
    expect(settingsJsonOf({}, { ...settingsFormOf({}), sky: "x".repeat(1000) }).ok).toBe(true);
  });

  test("the settings must be an object", () => {
    expect(settingsOf("[]").ok).toBe(false);
    expect(settingsOf("nope").ok).toBe(false);
    expect(settingsOf('{"sky":"void"}').ok).toBe(true);
  });
});

describe("spawn and objective", () => {
  const spot = { at: [4, 1, -2] as [number, number, number], axis: "X" as const, size: [4, 6] as [number, number] };

  test("a new spawn starts at the marked spot; an existing one at its own place", () => {
    expect(spawnFormOf(undefined, spot).at).toEqual(["4", "1", "-2"]);
    expect(spawnFormOf({ at: [1, 2, 3], yaw: 90 }, spot)).toEqual({ at: ["1", "2", "3"], yaw: "90" });
  });

  test("a spawn needs three position numbers and a finite turn", () => {
    expect(spawnOf({ at: ["1", "2", "3"], yaw: "180" })).toEqual({ ok: true, value: { at: [1, 2, 3], yaw: 180 } });
    expect(spawnOf({ at: ["1", "", "3"], yaw: "0" }).ok).toBe(false);
    expect(spawnOf({ at: ["1", "2", "3"], yaw: "Infinity" }).ok).toBe(false);
  });

  test("an objective needs a name, a position and a radius from more than 0 to MAX_RADIUS", () => {
    const form = objectiveFormOf(undefined, spot);
    expect(form.radius).toBe("");
    const good = { name: "the altar", at: ["0", "0", "-9"] as [string, string, string], radius: "3" };
    expect(objectiveOf(good)).toEqual({ ok: true, value: { name: "the altar", at: [0, 0, -9], radius: 3 } });
    expect(objectiveOf({ ...good, name: "  " }).ok).toBe(false);
    expect(objectiveOf({ ...good, name: "a".repeat(33) }).ok).toBe(false);
    expect(objectiveOf({ ...good, radius: "0" }).ok).toBe(false);
    expect(objectiveOf({ ...good, radius: String(MAX_RADIUS + 1) }).ok).toBe(false);
    expect(objectiveOf({ ...good, radius: String(MAX_RADIUS) }).ok).toBe(true);
  });

  test("rowOfKind finds the first entity of a kind, typed", () => {
    const entities: Entities = {
      rows: new Map([
        [3, { entity: 3, seq: 1, component: spawn(0) }],
        [4, { entity: 4, seq: 2, component: { Settings: { json: "{}" } } }],
      ]),
      gone: new Map(),
    };
    expect(rowOfKind(entities, "Settings")?.component.Settings.json).toBe("{}");
    expect(rowOfKind(entities, "Objective")).toBeUndefined();
    expect(rowOfKind(entities, "Spawn")?.component.Spawn.yaw).toBe(0);
  });
});

describe("atlas edges left as the world has them", () => {
  test("an atlas with no edges key starts with every edge checked, and Apply leaves the key out", () => {
    const tile: Json = { sky: "earth", atlas: { name: "a", tile: [0, 0], size: [2, 2] } };
    const form = settingsFormOf(tile);
    expect(form.edges).toEqual(possibleEdges([0, 0], [2, 2]));
    const out = settingsJsonOf(tile, form);
    expect(out.ok && JSON.parse(out.value).atlas).toEqual({ name: "a", tile: [0, 0], size: [2, 2] });
  });

  test("once an edge is toggled, the edges are written: the closed one is left out, the rest kept", () => {
    const tile: Json = { sky: "earth", atlas: { name: "a", tile: [0, 0], size: [2, 2] } };
    const form = settingsFormOf(tile);
    const closed = withEdge(form.edges, "east", false, possibleEdges([0, 0], [2, 2]));
    const out = settingsJsonOf(tile, { ...form, edges: closed });
    expect(out.ok && JSON.parse(out.value).atlas.edges).toEqual(["south"]);
  });

  test("toggling an edge off and back on leaves the key out again", () => {
    const tile: Json = { atlas: { name: "a", tile: [0, 0], size: [2, 2] } };
    const possible = possibleEdges([0, 0], [2, 2]);
    const form = settingsFormOf(tile);
    const back = withEdge(withEdge(form.edges, "east", false, possible), "east", true, possible);
    const out = settingsJsonOf(tile, { ...form, edges: back });
    expect(out.ok && "edges" in JSON.parse(out.value).atlas).toBe(false);
  });

  test("a stored edge the tile cannot have is dropped from the form, and not written back", () => {
    // the corner tile (0,0) of a 2x2 map has no west or north edge
    const tile: Json = { atlas: { name: "a", tile: [0, 0], size: [2, 2], edges: ["east", "west", "up"] } };
    const form = settingsFormOf(tile);
    expect(form.edges).toEqual(["east"]);
    const out = settingsJsonOf(tile, form);
    expect(out.ok && JSON.parse(out.value).atlas.edges).toEqual(["east"]);
  });
});

describe("the prop catalogue", () => {
  const HASH = "0102030405060708090a0b0c0d0e0f10";
  const good = (name: string, tags: string[] = []) => ({ hash: HASH, name, tags });

  test("reads each well-formed entry, keyed by its id", () => {
    const out = readCatalogue({ props: { crate: good("Crate", ["wood", "box"]) } });
    expect(out).toEqual([{ id: "crate", hash: HASH, name: "Crate", tags: ["wood", "box"] }]);
  });

  test("skips an entry with a bad hash, a missing name or bad tags, and keeps the rest", () => {
    const out = readCatalogue({
      props: {
        short: { hash: "0102", name: "Short", tags: [] },
        upper: { hash: HASH.toUpperCase(), name: "Upper", tags: [] },
        noName: { hash: HASH, tags: [] },
        numTag: { hash: HASH, name: "Num", tags: [1] },
        notArray: { hash: HASH, name: "Tags", tags: "wood" },
        ok: good("Fine"),
      },
    });
    expect(out.map((e) => e.id)).toEqual(["upper", "ok"]);
  });

  test("an entry with more than 64 tags, or a tag over 32 characters, is skipped", () => {
    const many = Array.from({ length: 65 }, (_, i) => `t${i}`);
    const long = "x".repeat(33);
    const out = readCatalogue({
      props: { many: good("Many", many), long: good("Long", [long]), edge: good("Edge", ["x".repeat(32)]) },
    });
    expect(out.map((e) => e.id)).toEqual(["edge"]);
  });

  test("anything that is not the catalogue's shape reads as no props", () => {
    expect(readCatalogue(null)).toEqual([]);
    expect(readCatalogue([])).toEqual([]);
    expect(readCatalogue({})).toEqual([]);
    expect(readCatalogue({ props: [] })).toEqual([]);
    expect(readCatalogue({ props: "crate" })).toEqual([]);
  });

  const entries: PropEntry[] = [
    { id: "crate", hash: HASH, name: "Crate", tags: ["wood"] },
    { id: "lamp", hash: HASH, name: "Street lamp", tags: ["light", "metal"] },
  ];

  test("a blank filter keeps every prop", () => {
    expect(filterCatalogue(entries, "   ")).toEqual(entries);
  });

  test("the filter matches a name or a tag, ignoring case", () => {
    expect(filterCatalogue(entries, "LAMP").map((e) => e.id)).toEqual(["lamp"]);
    expect(filterCatalogue(entries, "wood").map((e) => e.id)).toEqual(["crate"]);
    expect(filterCatalogue(entries, "boat")).toEqual([]);
  });
});

describe("props", () => {
  const BYTES = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
  const HEX = "0102030405060708090a0b0c0d0e0f10";
  const catalogue: PropEntry[] = [{ id: "crate", hash: HEX, name: "Crate", tags: [] }];
  const placed: Prop = {
    prop: BYTES,
    at: [25, 30, -12],
    yaw: 3,
    variant: 2,
    state: 1,
    channel: 7,
    text: "Keep out",
    owner: 42,
  };
  const row = (component: Component): Row => ({ entity: 1, seq: 1, component });

  test("the hex and the bytes of a prop are each other's", () => {
    expect(propHex(BYTES)).toBe(HEX);
    expect(propBytes(HEX)).toEqual(BYTES);
  });

  test("a placed prop shows its catalogue name, or the first 8 hex characters when there is none", () => {
    expect(propNameOf(BYTES, catalogue)).toBe("Crate");
    expect(propNameOf(BYTES, [])).toBe("unknown prop 01020304");
    expect(labelOf(row({ Prop: placed }), catalogue)).toBe('Prop "Crate"');
    expect(labelOf(row({ Prop: placed }))).toBe('Prop "unknown prop 01020304"');
  });

  test("a prop sorts after the portals and before the objective", () => {
    const e = applyChanges(cleared(), [
      { entity: 4, seq: 1, component: { Spawn: { at: [0, 0, 0], yaw: 0 } } },
      { entity: 3, seq: 1, component: { Prop: placed } },
      { entity: 2, seq: 1, component: { Objective: { name: "o", at: [0, 0, 0], radius: 1 } } },
    ]);
    expect(sortedRows(e).map((r) => r.entity)).toEqual([3, 2, 4]);
  });

  test("a new prop at a spot has no look, state, text, channel or owner yet", () => {
    const spot: PropSpot = { prop: HEX, at: [4, 6, -2], yaw: 5 };
    expect(newPropAt(spot)).toEqual({
      prop: BYTES,
      at: [4, 6, -2],
      yaw: 5,
      variant: 0,
      state: 0,
      channel: null,
      text: null,
      owner: null,
    });
  });

  test("a placed prop's form reads back as the same values", () => {
    const form = propFormOf(placed);
    expect(form).toEqual({ variant: "2", state: "1", text: "Keep out", channel: "7" });
    const back = propOf(form, placed, true);
    expect(back).toEqual({ ok: true, value: placed });
  });

  test("a form sets the look, state, text and, in Advanced, the channel; it keeps the owner", () => {
    const out = propOf({ variant: "7", state: "0", text: "  Hi  ", channel: "65535" }, placed, true);
    expect(out).toEqual({ ok: true, value: { ...placed, variant: 7, state: 0, text: "Hi", channel: 65535 } });
    const blank = propOf({ variant: "0", state: "0", text: "   ", channel: "" }, placed, true);
    expect(blank).toEqual({ ok: true, value: { ...placed, variant: 0, state: 0, text: null, channel: null } });
  });

  test("a Basic form keeps the channel the prop has", () => {
    const out = propOf({ variant: "1", state: "1", text: "", channel: "9" }, placed, false);
    expect(out).toEqual({ ok: true, value: { ...placed, variant: 1, state: 1, text: null } });
  });

  test("a form refuses a look, state, channel or text out of range", () => {
    const ok = { variant: "1", state: "1", text: "", channel: "" };
    expect(propOf({ ...ok, variant: "8" }, placed, true).ok).toBe(false);
    expect(propOf({ ...ok, variant: "-1" }, placed, true).ok).toBe(false);
    expect(propOf({ ...ok, variant: "1.5" }, placed, true).ok).toBe(false);
    expect(propOf({ ...ok, state: "8" }, placed, true).ok).toBe(false);
    expect(propOf({ ...ok, channel: "65536" }, placed, true).ok).toBe(false);
    expect(propOf({ ...ok, channel: "x" }, placed, true).ok).toBe(false);
    expect(propOf({ ...ok, text: "a".repeat(141) }, placed, true).ok).toBe(false);
    expect(propOf({ ...ok, text: "a".repeat(140) }, placed, true).ok).toBe(true);
    expect(propOf({ ...ok, text: "tab\there" }, placed, true).ok).toBe(false);
  });
});

describe("node forms", () => {
  const node: Node = { kind: "house", detail: 1, at: [4, 0, -8], size: [8, 6, 10], parent: null, recipe: null, seed: 42 };

  test("a node form reads back as the same node", () => {
    expect(nodeOf(nodeFormOf(node), null)).toEqual({ ok: true, value: node });
    expect(nodeOf(nodeFormOf({ ...node, parent: 7 }), 7)).toEqual({ ok: true, value: { ...node, parent: 7 } });
  });

  test("a form refuses a bad kind, detail, position, size or seed", () => {
    const f = nodeFormOf(node);
    expect(nodeOf({ ...f, kind: "House" }, null).ok).toBe(false);
    expect(nodeOf({ ...f, kind: "" }, null).ok).toBe(false);
    expect(nodeOf({ ...f, detail: "5" }, null).ok).toBe(false);
    expect(nodeOf({ ...f, at: ["1.5", "0", "0"] }, null).ok).toBe(false);
    expect(nodeOf({ ...f, size: ["0", "6", "10"] }, null).ok).toBe(false);
    expect(nodeOf({ ...f, size: ["65", "6", "10"] }, null).ok).toBe(false);
    expect(nodeOf({ ...f, seed: "9007199254740992" }, null).ok).toBe(false);
  });

  test("a blank recipe is no recipe, and a recipe is checked on the page", () => {
    const f = nodeFormOf(node);
    expect(nodeOf({ ...f, recipe: "  " }, null)).toEqual({ ok: true, value: { ...node, recipe: null } });
    expect(recipeProblem("{}")).toBeNull();
    expect(recipeProblem('{"version":1,"scale":"prop","seed":3,"size":[4,4,4],"ops":[]}')).toBeNull();
    expect(recipeProblem("[1]")).not.toBeNull();
    expect(recipeProblem("{")).not.toBeNull();
    expect(recipeProblem('{"scale":"huge"}')).not.toBeNull();
    expect(recipeProblem('{"size":[4,4]}')).not.toBeNull();
    expect(recipeProblem('{"a":"x\u0007"}')).not.toBeNull();
    expect(recipeProblem("x".repeat(16 * 1024 + 1))).not.toBeNull();
  });

  test("a new node starts at the marked spot, unrefined, with no recipe and a random seed", () => {
    const f = newNodeFormOf({ at: [3.7, 0, -2.2], axis: "X", size: [4, 8] });
    expect(f.at).toEqual(["3", "0", "-3"]);
    expect(f.detail).toBe("0");
    expect(f.recipe).toBe("");
    const seed = Number(f.seed);
    expect(Number.isInteger(seed) && seed >= 0 && seed < 2 ** 31).toBe(true);
    expect(newNodeFormOf(undefined).at).toEqual(["0", "0", "0"]);
  });

  test("a node's label is its kind", () => {
    expect(labelOf({ entity: 1, seq: 1, component: { Node: node } })).toBe("house (node)");
  });

  test("a trigger's label is its name, and triggers sort after the other kinds", () => {
    const trigger: Trigger = {
      name: "gate",
      watch: { Box: { min: [0, 0, 0], max: [1, 1, 1] } },
      on: ["Enter"],
      script: new Array<number>(16).fill(0),
      func: "on_event",
      params: "{}",
      owner: null,
      enabled: true,
      off: null,
    };
    expect(labelOf({ entity: 1, seq: 1, component: { Trigger: trigger } })).toBe('Trigger "gate"');
    const e = applyChanges(cleared(), [
      { entity: 5, seq: 1, component: { Trigger: trigger } },
      { entity: 9, seq: 1, component: { Settings: { json: "{}" } } },
      { entity: 2, seq: 1, component: { Spawn: { at: [0, 0, 0], yaw: 0 } } },
    ]);
    expect(sortedRows(e).map((r) => r.entity)).toEqual([2, 9, 5]);
  });
});

describe("painted biome forms", () => {
  test("a new painting is centred on the marked spot, in cells", () => {
    const f = newBiomeFormOf({ at: [160, 20, -40], axis: "X", size: [4, 6] });
    // block 160 is cell 10, block -40 cell -3; 16 cells on a side, centred
    expect(f).toEqual({ biome: "forest", at: ["2", "-11"], size: ["16", "16"] });
  });

  test("a form builds a painting, or says what's wrong", () => {
    const ok = biomePaintOf({ biome: "desert", at: ["-4", "7"], size: ["8", "64"] });
    expect(ok).toEqual({ ok: true, value: { at: [-4, 7], size: [8, 64], biome: "desert" } });
    expect(biomePaintOf(biomeFormOf({ at: [1, 2], size: [3, 4], biome: "swamp" }))).toEqual({
      ok: true,
      value: { at: [1, 2], size: [3, 4], biome: "swamp" },
    });
    expect(biomePaintOf({ biome: "lava", at: ["0", "0"], size: ["4", "4"] }).ok).toBe(false);
    expect(biomePaintOf({ biome: "forest", at: ["", "0"], size: ["4", "4"] }).ok).toBe(false);
    expect(biomePaintOf({ biome: "forest", at: ["0", "0"], size: ["0", "4"] }).ok).toBe(false);
    expect(biomePaintOf({ biome: "forest", at: ["0", "0"], size: ["4", "65"] }).ok).toBe(false);
    expect(biomeName("ash_wastes")).toBe("Ash wastes");
    expect(biomeName("beach")).toBe("Island beach");
  });
});

describe("presence", () => {
  const here = (players: string[]): Event => ({ type: "here", players });
  const link = (up: boolean): Event => ({ type: "link", up });

  test("nobody is known and the link is not yet reported at the start", () => {
    expect(nobody()).toEqual({ players: [], up: null });
  });

  test("a here event sets the list, sorted; an empty list clears it", () => {
    const p = presenceOf(nobody(), here(["Sam", "Ann"]));
    expect(p.players).toEqual(["Ann", "Sam"]);
    expect(p.up).toBe(null);
    expect(presenceOf(p, here([])).players).toEqual([]);
  });

  test("the link goes down, then up, and the list is kept through it", () => {
    let p = presenceOf(nobody(), here(["Ann"]));
    p = presenceOf(p, link(true));
    expect(p.up).toBe(true);
    p = presenceOf(p, link(false));
    expect(p.up).toBe(false);
    expect(p.players).toEqual(["Ann"]);
    p = presenceOf(p, link(true));
    expect(p).toEqual({ players: ["Ann"], up: true });
  });

  test("a here event leaves the link alone, and a link event leaves the list alone", () => {
    const down = presenceOf(nobody(), link(false));
    expect(presenceOf(down, here(["Sam"]))).toEqual({ players: ["Sam"], up: false });
    expect(presenceOf({ players: ["Sam"], up: null }, link(true))).toEqual({ players: ["Sam"], up: true });
  });

  test("other events leave the presence as it was, the same object", () => {
    const p = presenceOf(nobody(), here(["Ann"]));
    expect(presenceOf(p, { type: "selected", entity: null })).toBe(p);
    expect(presenceOf(p, { type: "picked", cell: [1, 2, 3] })).toBe(p);
  });

  test("a name keeps no control characters and at most 32 characters", () => {
    expect(shownName("a\u0007b\nc\u0000d")).toBe("abcd");
    expect(shownName("x".repeat(40))).toBe("x".repeat(32));
    expect(shownName("\u001b" + "y".repeat(33))).toBe("y".repeat(32));
    // counted by code point, so an emoji is one character
    expect([...shownName("😀".repeat(40))]).toHaveLength(32);
    expect(shownName("\u0007\n")).toBe("");
  });

  test("unknown and oversize names: empty ones are left out, the list is sorted and capped at 64", () => {
    expect(playerNames(["", "\u0001", "Sam", "Ann"])).toEqual(["Ann", "Sam"]);
    const many = Array.from({ length: 100 }, (_, i) => `p${String(i).padStart(3, "0")}`);
    const kept = playerNames(many);
    expect(kept).toHaveLength(64);
    expect(kept[0]).toBe("p000");
    expect(kept[63]).toBe("p063");
    expect(presenceOf(nobody(), here(many)).players).toHaveLength(64);
  });

  test("the link event is read, and a non-boolean one is refused", () => {
    expect(readEvent({ type: "link", up: false })).toEqual({ type: "link", up: false });
    expect(readEvent({ type: "link", up: "yes" })).toBe(null);
    expect(readEvent({ type: "link" })).toBe(null);
  });
});


// A form that follows its entity: a clean form adopts a new value and seq, a form with edits keeps
// them and reports a conflict, and the seq of an own Apply is adopted without taking the form.
describe("followState", () => {
  const base = { name: "a", x: "1" };
  const fresh = { name: "b", x: "2" };

  test("a clean form adopts the new value and seq", () => {
    const r = followState({ form: { ...base }, base, fresh, seq: 9, expectSeq: 7, own: false });
    expect(r).toEqual({ action: "adopt", expect: 9, form: fresh });
  });

  test("a form with unsaved edits keeps them and reports a conflict", () => {
    const form = { name: "mine", x: "1" };
    const r = followState({ form, base, fresh, seq: 9, expectSeq: 7, own: false });
    expect(r).toEqual({ action: "conflict" });
  });

  test("an own Apply that completed adopts the seq only, keeping the form's edits", () => {
    const form = { name: "mine", x: "1" };
    const r = followState({ form, base, fresh, seq: 9, expectSeq: 7, own: true });
    expect(r).toEqual({ action: "adopt", expect: 9 });
  });

  test("the same seq keeps the form, clean or not", () => {
    expect(followState({ form: { ...base }, base, fresh, seq: 7, expectSeq: 7, own: false })).toEqual({ action: "keep" });
    const form = { name: "mine", x: "1" };
    expect(followState({ form, base, fresh, seq: 7, expectSeq: 7, own: false })).toEqual({ action: "keep" });
  });
});

describe("sameValue", () => {
  test("a value the server rounded to 32-bit floats matches when asked to", () => {
    const sent = { at: [1.1, 2, 3] };
    const back = { at: [Math.fround(1.1), 2, 3] };
    expect(sameValue(sent, back, true)).toBe(true);
    expect(sameValue(sent, back)).toBe(false);
    expect(sameValue(sent, { at: [1.2, 2, 3] }, true)).toBe(false);
  });
});

describe("confirmTextFor", () => {
  test("a paid (keyed) portal says that removing it refunds only in its first minute", () => {
    expect(confirmTextFor("remove", true)).toBe("Removing a paid portal refunds its Authority only if it was placed in the last minute.");
  });

  test("an unpaid entity gets the plain question", () => {
    expect(confirmTextFor("remove", false)).toBe("Remove this from the world?");
  });

  test("Build asks, whether or not the node is keyed", () => {
    expect(confirmTextFor("build", false)).toBe("Build this node into blocks? You can undo the build, but not redo it.");
    expect(confirmTextFor("build", true)).toBe("Build this node into blocks? You can undo the build, but not redo it.");
  });
});

describe("box, fill, slice and rights", () => {
  const box: Event = { type: "box", min: [0, 0, 0], max: [3, 1, 3], cells: 32, why: null };

  test("the tool state starts with Solid, one block, no slice, orbit, editing, and nothing known", () => {
    expect(startTools()).toEqual({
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
      paste: { turn: 0, mirror: false, air: false },
      templateSaved: false,
    });
  });

  test("a box event sets the box, with its reason when the rules refuse it", () => {
    const t = toolStateOf(startTools(), box);
    expect(t.box).toEqual({ min: [0, 0, 0], max: [3, 1, 3], cells: 32, why: null });
    const refused = toolStateOf(t, { type: "box", min: [0, 0, 0], max: [63, 1, 3], cells: 512, why: "TooBig" });
    expect(refused.box?.why).toBe("TooBig");
  });

  test("fill_done sets the last fill for the page's own fill (a ref)", () => {
    const t = toolStateOf(startTools(), { type: "fill_done", ref: 5, changed: 16, left: 0 });
    expect(t.lastFill).toEqual({ changed: 16, left: 0 });
  });

  test("a fill_done with a null ref (an undo or redo answer) leaves the last fill as it was", () => {
    const none = toolStateOf(startTools(), { type: "fill_done", ref: null, changed: 0, left: 4 });
    expect(none.lastFill).toBe(null);
    const t = toolStateOf(startTools(), { type: "fill_done", ref: 5, changed: 16, left: 0 });
    expect(toolStateOf(t, { type: "fill_done", ref: null, changed: 3, left: 0 })).toBe(t);
  });

  test("no_box drops the box and leaves the rest of the state alone", () => {
    const boxed = toolStateOf(startTools(), box);
    const t = toolStateOf(boxed, { type: "no_box" });
    expect(t.box).toBe(null);
    expect(t).toEqual({ ...boxed, box: null });
    expect(toolStateOf(startTools(), { type: "no_box" }).box).toBe(null);
    expect(readEvent({ type: "no_box" })).toEqual({ type: "no_box" });
  });

  test("the client's view and play events are read, and a bad view is refused", () => {
    expect(readEvent({ type: "view", mode: "plan" })).toEqual({ type: "view", mode: "plan" });
    expect(readEvent({ type: "view", mode: "top" })).toBe(null);
    expect(readEvent({ type: "play", on: true })).toEqual({ type: "play", on: true });
    expect(readEvent({ type: "play", on: "yes" })).toBe(null);
  });

  test("view takes the client's mode (V), and play its on flag (P)", () => {
    const plan = toolStateOf(startTools(), { type: "view", mode: "plan" });
    expect(plan.view).toBe("plan");
    expect(toolStateOf(plan, { type: "view", mode: "orbit" }).view).toBe("orbit");
    const playing = toolStateOf(startTools(), { type: "play", on: true });
    expect(playing.playing).toBe(true);
    expect(toolStateOf(playing, { type: "play", on: false }).playing).toBe(false);
  });

  test("a new world goes back to a Solid fill with no Replace block", () => {
    let t = toolStateOf(startTools(), { type: "fill_done", ref: 2, changed: 4, left: 0 });
    t = { ...t, fillMode: "replace", replaceFrom: "old_block" };
    const next = toolStateOf(t, { type: "ready", world: "islands", palette: ["stone"] });
    expect(next.fillMode).toBe("solid");
    expect(next.replaceFrom).toBe(null);
    expect(next.lastFill).toBe(null);
    expect(next.brush).toBe(t.brush);
  });

  test("a slice event sets the layer, and null turns it off", () => {
    const on = toolStateOf(startTools(), { type: "slice", top: 4 });
    expect(on.slice).toBe(4);
    expect(toolStateOf(on, { type: "slice", top: null }).slice).toBe(null);
  });

  test("rights are kept from the rights event", () => {
    const t = toolStateOf(startTools(), { type: "rights", editor: false, plots: 2 });
    expect(t.rights).toEqual({ editor: false, plots: 2 });
  });

  test("a new world drops the box and the last fill but keeps the slice", () => {
    let t = toolStateOf(startTools(), box);
    t = toolStateOf(t, { type: "fill_done", ref: 1, changed: 32, left: 0 });
    t = toolStateOf(t, { type: "slice", top: 2 });
    const next = toolStateOf(t, { type: "ready", world: "yard", palette: ["stone"] });
    expect(next.box).toBe(null);
    expect(next.lastFill).toBe(null);
    expect(next.slice).toBe(2);
  });

  test("copy_done sets the clipboard's size and solid count, and a new copy replaces it", () => {
    const t = toolStateOf(startTools(), { type: "copy_done", ref: 3, size: [4, 2, 4], solid: 20 });
    expect(t.clip).toEqual({ size: [4, 2, 4], solid: 20 });
    const again = toolStateOf(t, { type: "copy_done", ref: null, size: [1, 1, 8], solid: 8 });
    expect(again.clip).toEqual({ size: [1, 1, 8], solid: 8 });
  });

  test("a new world clears the clipboard and resets the paste options, but keeps the slice", () => {
    let t = toolStateOf(startTools(), { type: "copy_done", ref: 3, size: [4, 2, 4], solid: 20 });
    t = { ...t, paste: { turn: 2, mirror: true, air: true } };
    t = toolStateOf(t, { type: "slice", top: 5 });
    const next = toolStateOf(t, { type: "ready", world: "yard", palette: ["stone"] });
    expect(next.clip).toBe(null);
    expect(next.paste).toEqual({ turn: 0, mirror: false, air: false });
    expect(next.slice).toBe(5);
  });

  test("an event this reducer does not hold leaves the state as it was (the same object)", () => {
    const t = toolStateOf(startTools(), box);
    expect(toolStateOf(t, { type: "selected", entity: null })).toBe(t);
    expect(toolStateOf(t, { type: "here", players: ["Ann"] })).toBe(t);
  });

  test("a box's size is its inclusive corners, so each side is the difference plus one", () => {
    expect(boxSize({ min: [0, 0, 0], max: [3, 1, 3] })).toEqual([4, 2, 4]);
    expect(boxSize({ min: [5, 2, -1], max: [5, 2, -1] })).toEqual([1, 1, 1]);
  });

  test("a block is a quarter of a metre, so 4 blocks are 1 m", () => {
    expect(BLOCK_M).toBe(0.25);
    expect(boxSize({ min: [0, 0, 0], max: [3, 1, 3] }).map((n) => n * BLOCK_M)).toEqual([1, 0.5, 1]);
  });

  test("a turn swaps x and z on an odd number of quarter turns only", () => {
    expect(turnedSize([4, 2, 8], 0)).toEqual([4, 2, 8]);
    expect(turnedSize([4, 2, 8], 1)).toEqual([8, 2, 4]);
    expect(turnedSize([4, 2, 8], 2)).toEqual([4, 2, 8]);
    expect(turnedSize([4, 2, 8], 3)).toEqual([8, 2, 4]);
  });
});

describe("the page's tool commands", () => {
  test("fill_mode sends the source block only with Replace", () => {
    expect(fillModeCommand("replace", "stone")).toEqual({ type: "fill_mode", mode: "replace", from: "stone" });
    expect(fillModeCommand("solid", "stone")).toEqual({ type: "fill_mode", mode: "solid", from: null });
    expect(fillModeCommand("replace", null)).toEqual({ type: "fill_mode", mode: "replace", from: null });
  });

  test("each tool command is a command the bridge accepts, with exactly its fields", () => {
    const all = [
      fillModeCommand("hollow", null),
      fillModeCommand("replace", "grass"),
      brushCommand("m4"),
      sliceCommand(4),
      sliceCommand(null),
      viewCommand("plan"),
      playCommand(true),
      fillCommand(9),
      copyCommand(10),
      pasteModeCommand({ turn: 3, mirror: true, air: false }),
      pasteCommand(11),
    ];
    for (const c of all) expect(isCommand(c)).toBe(true);
    expect(Object.keys(brushCommand("m1")).sort()).toEqual(["size", "type"]);
    expect(Object.keys(sliceCommand(null)).sort()).toEqual(["top", "type"]);
    expect(fillCommand(9)).toEqual({ type: "fill", ref: 9 });
    expect(copyCommand(10)).toEqual({ type: "copy", ref: 10 });
    expect(pasteCommand(11)).toEqual({ type: "paste", ref: 11 });
    expect(pasteModeCommand({ turn: 1, mirror: false, air: true })).toEqual({ type: "paste_mode", turn: 1, mirror: false, air: true });
    expect(Object.keys(pasteModeCommand({ turn: 0, mirror: false, air: false })).sort()).toEqual(["air", "mirror", "turn", "type"]);
  });
});

describe("undo and redo depths", () => {
  const depths = (e: unknown) => readEvent(e) as Event;

  const none = { undoBuys: false, undoTakesBack: false, redoBuys: false, redoTakesBack: false };

  test("nothing is known until the editor says: both buttons are empty", () => {
    expect(historyButtons(historyNone(), null)).toEqual({
      undo: { enabled: false, kind: null },
      redo: { enabled: false, kind: null },
    });
  });

  test("a history event sets the depths and the four paid flags", () => {
    const e = depths({ type: "history", undo: 2, redo: 1, undo_buys: true, undo_takes_back: false, redo_buys: false, redo_takes_back: true });
    expect(historyOf(historyNone(), e)).toEqual({
      undo: 2,
      redo: 1,
      undoBuys: true,
      undoTakesBack: false,
      redoBuys: false,
      redoTakesBack: true,
    });
  });

  test("other events leave the depths as they were (the same object)", () => {
    const h = historyNone();
    expect(historyOf(h, { type: "link", up: true })).toBe(h);
  });

  test("undo is enabled with a step to take, redo with one to redo", () => {
    expect(historyButtons({ undo: 1, redo: 0, ...none }, true)).toEqual({
      undo: { enabled: true, kind: null },
      redo: { enabled: false, kind: null },
    });
    expect(historyButtons({ undo: 0, redo: 2, ...none, redoBuys: true }, true)).toEqual({
      undo: { enabled: false, kind: null },
      redo: { enabled: true, kind: "buy" },
    });
  });

  test("a paid next step asks first, a buy or a take-back by what it does; the link down disables both", () => {
    const h = { undo: 1, redo: 1, undoTakesBack: true, redoBuys: true, undoBuys: false, redoTakesBack: false };
    expect(historyButtons(h, true)).toEqual({
      undo: { enabled: true, kind: "take-back" },
      redo: { enabled: true, kind: "buy" },
    });
    expect(historyButtons(h, false)).toEqual({
      undo: { enabled: false, kind: "take-back" },
      redo: { enabled: false, kind: "buy" },
    });
    expect(historyButtons(h, null).undo.enabled).toBe(true);
  });

  test("an undo that buys asks for the purchase, not the take-back", () => {
    expect(historyButtons({ undo: 1, redo: 0, ...none, undoBuys: true }, true).undo.kind).toBe("buy");
  });
});

describe("confirmTextFor the paid portal history kinds", () => {
  test("taking back a paid portal says the refund needs the last minute", () => {
    expect(confirmTextFor("take-back", false)).toBe(
      "Taking back a paid portal refunds its Authority only if it was placed in the last minute.",
    );
  });

  test("putting a paid portal back is a new purchase of 30 Authority", () => {
    expect(confirmTextFor("buy", false)).toBe("This puts the portal back as a new purchase: 30 Authority.");
  });
});

describe("stepAction: what a key for undo or redo does", () => {
  test("an empty or unlinked step is ignored", () => {
    expect(stepAction({ enabled: false, kind: null }, true)).toBe("ignore");
    expect(stepAction({ enabled: false, kind: "buy" }, true)).toBe("ignore");
  });

  test("a plain step is sent", () => {
    expect(stepAction({ enabled: true, kind: null }, false)).toBe("send");
  });

  test("a paid step opens its confirm, never sends: with the trigger there it confirms, without it nothing happens", () => {
    expect(stepAction({ enabled: true, kind: "buy" }, true)).toBe("confirm");
    expect(stepAction({ enabled: true, kind: "take-back" }, true)).toBe("confirm");
    expect(stepAction({ enabled: true, kind: "take-back" }, false)).toBe("ignore");
  });
});

describe("saving the clipboard as a template", () => {
  const form = { name: "market_stall", tags: ["town_shop"], ground: 1, anchors: [{ name: "door", kind: 0, at: [2, 1, 4] as [number, number, number], facing: 2 }] };

  test("the command carries the form and the ref, and the page's own check accepts it", () => {
    const c = saveTemplateCommand(9, form);
    expect(c).toEqual({ type: "save_template", name: "market_stall", tags: ["town_shop"], ground: 1, anchors: form.anchors, ref: 9 });
    expect(isCommand(c)).toBe(true);
  });

  test("a template_saved event marks it saved, and a new copy clears the mark", () => {
    let t = toolStateOf(startTools(), { type: "copy_done", ref: 1, size: [4, 2, 4], solid: 5 });
    t = toolStateOf(t, { type: "template_saved", ref: 9 });
    expect(t.templateSaved).toBe(true);
    expect(toolStateOf(t, { type: "copy_done", ref: 2, size: [1, 1, 1], solid: 1 }).templateSaved).toBe(false);
  });

  test("the form names what is wrong before anything is sent", () => {
    expect(templateFormProblem(form)).toBeNull();
    expect(templateFormProblem({ ...form, name: "Market Stall" })).toMatch(/Name/);
    expect(templateFormProblem({ ...form, tags: ["a b"] })).toMatch(/Tags/);
    expect(templateFormProblem({ ...form, anchors: [{ ...form.anchors[0]!, name: "" }] })).toMatch(/Anchors/);
    expect(tagsOf("town_shop, town_house  inn,")).toEqual(["town_shop", "town_house", "inn"]);
  });
});
