// The world editor page (/edit?world=<id>). It signs in as /play does, asks the directory whether
// this account may use Advanced controls, starts the WebAssembly client in edit mode on the
// canvas, and lays out the tools, the inspector and the entity list around it. The client's
// events are installed before the client starts, so none is missed.

import { Alert, Box, Button, Center, Flex, Group, Stack, Text } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, ApiError, messageOf, post, worldUrl } from "../../api/client";
import { useApi } from "../../api/hooks";
import type { Inventory, Me, Token, WorldEntry, Worlds } from "../../api/types";
import { loadClient, webgpuProblem } from "../../game/wasm";
import { setPageContext } from "../../report/context";
import { type Brush, type Command, type FillChoice, type NodePreview, type Tool, type Trigger, type Vec3, type ViewChoice, onEvent, sendCommand } from "../../game/editor";
import { chooseBlock } from "./BlockPalette";
import { EditorHeader, type Mode } from "./EditorHeader";
import { EntityList } from "./EntityList";
import { Inspector } from "./Inspector";
import { chooseProp, useCatalogue } from "./PropCatalogue";
import { NewBiomePaint } from "./BiomePaint";
import { NewNode } from "./NewNode";
import { NewPortal } from "./NewPortal";
import { NewTrigger } from "./NewTrigger";
import { ScriptsPanel, type ScriptResult } from "./ScriptsPanel";
import { scriptAnswer } from "./scripts";
import { TriggerInspector } from "./TriggerInspector";
import { PlaceProp } from "./PlaceProp";
import { ObjectivePanel, SpawnPanel } from "./SpawnObjective";
import { GeneratorPreview } from "./GeneratorPreview";
import { SettingsPanel } from "./SettingsPanel";
import {
  applyChanges,
  cleared,
  dropEdit,
  type Edits,
  type History,
  historyButtons,
  historyNone,
  historyOf,
  kindOf,
  nobody,
  type Presence,
  presenceOf,
  type PanelKind,
  propBytes,
  propNameOf,
  type PropSpot,
  refuseEdit,
  resendEdit,
  retryCommand,
  stepAction,
  rowOfKind,
  type Row,
  type RowOf,
  type Entities,
  sentEdit,
  settleEdit,
  sortedRows,
  type Spot,
  brushCommand,
  copyCommand,
  saveTemplateCommand,
  type TemplateForm,
  fillCommand,
  fillModeCommand,
  type PasteMode,
  pasteCommand,
  pasteModeCommand,
  playCommand,
  sliceCommand,
  startTools,
  type ToolState,
  toolStateOf,
  viewCommand,
} from "./state";
import { ToolRail } from "./ToolRail";
import { shortcutFor, targetOf } from "./shortcuts";

const CANVAS = "editor-game";

interface ShortcutActions {
  // each returns true when it did something; the key's default is prevented only then
  undo: () => boolean;
  redo: () => boolean;
  remove: () => boolean;
  deselect: () => boolean;
  /** copies the marked box (the Copy button) */
  copy: () => boolean;
  /** picks the Paste tool, when there is a clipboard */
  paste: () => boolean;
  /** turns the Paste tool a quarter, and mirrors it: only with the Paste tool held */
  turn: () => boolean;
  mirror: () => boolean;
  /** the link to the world is up: undo and redo wait for it */
  linkUp: boolean;
}

/** The page's keys (see shortcuts.ts), on the window, so they work wherever the focus is except in
 *  a field or under an open dialog. A shortcut that does something has its default prevented; the
 *  event is not stopped, so it still reaches the canvas, and the game's own Back on Escape and
 *  Backspace also runs. That is accepted: stopping it here would also hide the key from anything
 *  listening below the window. The actions are read fresh on each key, so the listener is set up
 *  once. */
function useEditorShortcuts(actions: ShortcutActions) {
  const latest = useRef(actions);
  useEffect(() => {
    latest.current = actions;
  });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = shortcutFor({
        key: e.key,
        ctrlKey: e.ctrlKey,
        metaKey: e.metaKey,
        shiftKey: e.shiftKey,
        altKey: e.altKey,
        repeat: e.repeat,
        target: targetOf(e.target),
        // a Mantine modal (the Remove and Build confirms) marks itself aria-modal while open
        modalOpen: document.querySelector('[aria-modal="true"]') !== null,
      });
      if (s === null) return;
      const a = latest.current;
      if ((s === "undo" || s === "redo") && !a.linkUp) return;
      if (a[s]()) e.preventDefault();
    };
    // capture, so the listener sees an open dialog before the dialog's own Escape closes it
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}

export function EditorPage() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [world, setWorld] = useState<WorldEntry>();
  const [status, setStatus] = useState("Opening the editor…");
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  // the latest refusal of an edit; cleared by the next `done`, when an edit goes through
  const [refusal, setRefusal] = useState<string>();
  const [canAdvanced, setCanAdvanced] = useState(false);
  const [mode, setMode] = useState<Mode>("basic");
  const [tool, setTool] = useState<Tool>("select");
  const [entities, setEntities] = useState<Entities>(cleared);
  const [selected, setSelected] = useState<number | null>(null);
  // who else is here, and whether the link to the world is up (see state.ts)
  const [presence, setPresence] = useState<Presence>(nobody);
  // the undo and redo depths the client last said (see the `history` event)
  const [history, setHistory] = useState<History>(historyNone);
  /** what the client says the selected node would build */
  const [nodePreview, setNodePreview] = useState<NodePreview>();
  // the world's block names (from `ready`) and the one the page has chosen to paint with
  const [palette, setPalette] = useState<string[]>([]);
  const [block, setBlock] = useState<string>();
  // the catalogue prop the Prop tool places, by hash
  const [prop, setProp] = useState<string>();
  // the fill, brush, slice, view and play, and the box and last fill the client reports (see state.ts)
  const [tools, setTools] = useState<ToolState>(startTools);
  // the open portal edits, by ref (see state.ts); refs are numbered here and never reused
  const [edits, setEdits] = useState<Edits>(() => new Map());
  const editsRef = useRef(edits);
  useEffect(() => {
    editsRef.current = edits;
  }, [edits]);
  const nextRef = useRef(1);
  // stable, so the new-portal form's close effect runs when its edit settles, not on every render
  const closeSpot = useCallback(() => setSpot(undefined), []);
  // where the Prop tool last marked a spot: a place-prop form opens there, keyed by its number
  const [propSpot, setPropSpot] = useState<{ id: number; spot: PropSpot }>();
  const closePropSpot = useCallback(() => setPropSpot(undefined), []);
  // the catalogue of accepted props, loaded once for the rail, the list and the inspector
  const catalogue = useCatalogue();
  // where the Portal tool last marked a spot: a new-portal form opens there, keyed by its number
  const [spot, setSpot] = useState<{ id: number; spot: Spot }>();
  const spotSeq = useRef(0);
  // the advanced panel opened by a button (World settings, Add spawn, Add objective) with nothing
  // selected; a selected Spawn, Objective or Settings entity shows its own panel instead
  const [panelOpen, setPanelOpen] = useState<PanelKind>();
  // the Add node form, opened by its button with nothing selected (Advanced only)
  const [nodeOpen, setNodeOpen] = useState(false);
  const closeNode = useCallback(() => setNodeOpen(false), []);
  // the Paint biome form, opened by its button with nothing selected (Advanced only)
  const [biomeOpen, setBiomeOpen] = useState(false);
  const closeBiome = useCallback(() => setBiomeOpen(false), []);
  // the Scripts panel and the New trigger form, opened by their buttons with nothing selected (Advanced only)
  const [scriptsOpen, setScriptsOpen] = useState(false);
  const closeScripts = useCallback(() => setScriptsOpen(false), []);
  const [triggerOpen, setTriggerOpen] = useState(false);
  const closeTrigger = useCallback(() => setTriggerOpen(false), []);
  // the world's answer to the last script the page sent, and the script hashes it kept this session
  const [scriptResult, setScriptResult] = useState<ScriptResult>();
  const [kept, setKept] = useState<string[]>([]);
  const keepScript = useCallback((hash: string) => setKept((prev) => (prev.includes(hash) ? prev : [...prev, hash])), []);
  // the block the pointer last picked: a trigger's box corner can take it
  const [picked, setPicked] = useState<Vec3>();
  // the worlds to lead to, and the player's keys to pair with (both for the portal forms)
  const worldList = useApi<Worlds>("/api/worlds");
  const inventory = useApi<Inventory>("/api/inventory");
  const worlds: WorldEntry[] = worldList.data?.worlds ?? [];
  const items = inventory.data?.items ?? [];
  const itemsError = inventory.error?.message;

  useEffect(() => {
    let cancelled = false;

    // installed first, so the client's first events (sent as it starts) are not lost
    const off = onEvent((e) => {
      switch (e.type) {
        case "ready":
          // a new world: nothing from the last one (its entities, its tombstones) still holds
          setEntities(cleared());
          setSelected(null);
          setRefusal(undefined);
          setNotice(undefined);
          setEdits(new Map());
          setSpot(undefined);
          setPropSpot(undefined);
          setPanelOpen(undefined);
          setNodeOpen(false);
          setNodePreview(undefined);
          setPalette(e.palette);
          setBlock(undefined);
          setProp(undefined);
          setTools((prev) => toolStateOf(prev, e));
          // a new world opens on the Select tool: the page and the client both go back to it, so the
          // rail's highlight and the client's tool agree
          setTool("select");
          // and a Solid fill, the one the reset state above holds (the client's fill mode starts there too)
          try {
            sendCommand({ type: "tool", tool: "select" });
            sendCommand(fillModeCommand("solid", null));
          } catch (err) {
            setNotice(messageOf(err));
          }
          break;
        case "entities":
          setEntities((prev) => applyChanges(prev, e.changes));
          break;
        case "selected":
          setSelected(e.entity);
          // selecting an entity shows its own panel, in place of a panel opened by a button
          if (e.entity !== null) {
            setPanelOpen(undefined);
            setNodeOpen(false);
            setScriptsOpen(false);
            setTriggerOpen(false);
          }
          break;
        case "refused":
          // a refusal of an open portal edit is shown by its form; any other goes in the banner
          if (e.ref === null || !editsRef.current.has(e.ref)) setRefusal(e.text);
          setEdits((prev) => settleEdit(prev, e));
          // a refusal with no ref may be the answer to a script check, which would wait for ever without it
          {
            const answer = scriptAnswer(e);
            if (answer) setScriptResult(answer);
          }
          break;
        case "done":
          setRefusal(undefined);
          setEdits((prev) => settleEdit(prev, e));
          break;
        case "history":
          setHistory((prev) => historyOf(prev, e));
          break;
        case "spot":
          spotSeq.current += 1;
          setSpot({ id: spotSeq.current, spot: { at: e.at, axis: e.axis, size: e.size } });
          setPropSpot(undefined);
          break;
        case "prop_spot":
          spotSeq.current += 1;
          setPropSpot({ id: spotSeq.current, spot: { prop: e.prop, at: e.at, yaw: e.yaw } });
          setSpot(undefined);
          break;
        case "here":
        case "link":
          setPresence((prev) => presenceOf(prev, e));
          break;
        case "node_preview":
          setNodePreview({ node: e.node, blocks: e.blocks, tooBig: e.too_big });
          break;
        case "picked":
          setPicked(e.cell);
          break;
        case "script_done":
          setScriptResult({ kind: "done", hash: e.hash });
          break;
        case "script_refused":
          setScriptResult({ kind: "refused", why: e.why, message: e.message });
          break;
        case "box":
        case "no_box":
        case "fill_done":
        case "slice":
        case "view":
        case "play":
        case "rights":
        case "copy_done":
        case "template_saved":
          setTools((prev) => toolStateOf(prev, e));
          break;
        default:
          break;
      }
    });
    window.vox_status = (text) => setStatus(text);
    window.vox_ready = () => {
      setReady(true);
      canvas.current?.focus();
    };
    window.vox_error = (text) => setError(text);

    const checkAdvanced = async (id: string) => {
      try {
        await api(`/api/worlds/editors?world=${encodeURIComponent(id)}`);
        if (!cancelled) setCanAdvanced(true);
      } catch (err) {
        // 403 is the normal answer for someone who may only use the basic tools
        if (err instanceof ApiError && err.status === 403) return;
        console.error(err);
        if (!cancelled) setNotice(`Could not check your editing rights: ${messageOf(err)}`);
      }
    };

    (async () => {
      const me = await api<Me>("/api/me");
      if (!me.name) return void (location.href = "/");
      if (!me.character) return void (location.href = "/create");
      const want = new URLSearchParams(location.search).get("world") ?? "";
      const t = await post<Token>("/api/token");
      // the id ("yard") is what links carry; a name ("The Yard") is accepted for links made by other pages
      // with no world named (the page's own link, /edit), the first world on the list
      const found = want ? (t.worlds.find((w) => w.id === want) ?? t.worlds.find((w) => w.name === want)) : t.worlds[0];
      if (!found) throw new Error(want ? `there is no world called ${want}` : "there is no world to edit");
      if (cancelled) return;
      setWorld(found);
      setPageContext({ world: `${found.name} (${found.id}), editing` });
      document.title = `Edit ${found.name} · Vox`;
      void checkAdvanced(found.id);
      // as the play page does: before megabytes of client, can this browser draw it at all?
      const why = await webgpuProblem();
      if (why) throw new Error(why);
      if (cancelled) return;
      setStatus("Loading the client…");
      const start = await loadClient();
      if (cancelled) return;
      setStatus(`Opening ${found.name}…`);
      start({
        canvas: `#${CANVAS}`,
        url: worldUrl(found.url),
        token: t.token,
        name: t.name,
        model: t.character.model,
        wear: t.character.wear,
        edit: true,
      });
    })().catch((err) => {
      if (!cancelled) setError(messageOf(err));
    });

    return () => {
      cancelled = true;
      off();
      delete window.vox_status;
      delete window.vox_ready;
      delete window.vox_error;
    };
  }, []);

  // sends a command to the client; a failure (no editor running) is shown like a refusal
  const send = (c: Command) => {
    try {
      sendCommand(c);
    } catch (err) {
      setNotice(messageOf(err));
    }
  };

  // the Delete key opens the same confirm as the selected entity's Remove button (none shows when
  // nothing is selected, or the button is disabled, so the key then does nothing and is not prevented)
  const askRemove = (): boolean => {
    const trigger = document.querySelector<HTMLButtonElement>('[data-shortcut="remove"]');
    if (!trigger || trigger.disabled) return false;
    trigger.click();
    return true;
  };
  // Escape clears the selection, as the page's own buttons do (see openPanel); with nothing
  // selected there is nothing to tell the game
  const deselect = (): boolean => {
    if (selected === null) return false;
    setSelected(null);
    send({ type: "select", entity: null });
    return true;
  };
  // Undo and Redo as the buttons do (stepAction decides): nothing when the button is empty or the
  // link is down; a paid step opens the same confirm the button opens (its trigger is marked for the
  // key), and only that confirm sends it. A paid step is never sent from here.
  const takeStep = (kind: "undo" | "redo"): boolean => {
    const trigger = document.querySelector<HTMLButtonElement>(`[data-shortcut="${kind}"]`);
    const action = stepAction(historyButtons(history, presence.up)[kind], trigger !== null && !trigger.disabled);
    if (action === "send") {
      send({ type: kind });
      return true;
    }
    if (action === "confirm" && trigger) {
      trigger.click();
      return true;
    }
    return false;
  };
  useEditorShortcuts({
    undo: () => takeStep("undo"),
    redo: () => takeStep("redo"),
    remove: askRemove,
    deselect,
    // the same as the buttons: a copy needs a marked box, a paste needs a clipboard (the rail shows it then)
    copy: () => {
      if (tools.box === null) return false;
      copyBox();
      return true;
    },
    paste: () => {
      if (tools.clip === null) return false;
      pickTool("paste");
      return true;
    },
    turn: () => {
      if (tool !== "paste") return false;
      pickPaste({ ...tools.paste, turn: ((tools.paste.turn + 1) % 4) as PasteMode["turn"] });
      return true;
    },
    mirror: () => {
      if (tool !== "paste") return false;
      pickPaste({ ...tools.paste, mirror: !tools.paste.mirror });
      return true;
    },
    linkUp: presence.up !== false,
  });

  // sends one portal edit; a failure (no editor running) is recorded as its refusal
  const sendEdit = (ref: number, c: Command) => {
    try {
      sendCommand(c);
    } catch (err) {
      setEdits((prev) => refuseEdit(prev, ref, "NotRunning", messageOf(err)));
    }
  };

  // starts an edit: a fresh ref, the command built with it, sent. The caller's form follows the ref.
  const submit = (make: (ref: number) => Command): number => {
    const ref = nextRef.current;
    nextRef.current += 1;
    const c = make(ref);
    // set here, not only in the effect: a retry or a second submit in the same tick reads it
    const next = sentEdit(editsRef.current, ref, c);
    editsRef.current = next;
    setEdits(next);
    sendEdit(ref, c);
    return ref;
  };

  // resends a refused-Unavailable edit: the same command with the same ref (never charged twice)
  const retry = (ref: number) => {
    const c = retryCommand(editsRef.current, ref);
    if (!c) return;
    setEdits((prev) => resendEdit(prev, ref));
    sendEdit(ref, c);
  };

  const forget = (ref: number) => setEdits((prev) => dropEdit(prev, ref));

  const pickTool = (t: Tool) => {
    setTool(t);
    send({ type: "tool", tool: t });
  };

  // choosing a block paints with it: the Blocks tool is held, then the block command is sent
  const pickBlock = (name: string) => {
    setBlock(name);
    pickTool("blocks");
    send(chooseBlock(name));
  };

  // choosing a catalogue prop places it with the Prop tool: the prop is sent first, then the tool
  const pickProp = (hash: string) => {
    setProp(hash);
    send(chooseProp(hash));
    pickTool("prop");
  };

  // the fill mode and the brush: the page's own choices, set here and sent (the client sends no event
  // back for them)
  const pickFillMode = (mode: FillChoice, from: string | null) => {
    setTools((prev) => ({ ...prev, fillMode: mode, replaceFrom: from }));
    send(fillModeCommand(mode, from));
  };
  const pickBrush = (size: Brush) => {
    setTools((prev) => ({ ...prev, brush: size }));
    send(brushCommand(size));
  };
  // the slice comes back from the client as an event; the view and play are the page's own choices
  const pickSlice = (top: number | null) => send(sliceCommand(top));
  const pickView = (mode: ViewChoice) => {
    setTools((prev) => ({ ...prev, view: mode }));
    send(viewCommand(mode));
  };
  const pickPlay = (on: boolean) => {
    setTools((prev) => ({ ...prev, playing: on }));
    send(playCommand(on));
  };
  // sends the Box tool's box as a fill, with a fresh ref; the client answers with fill_done carrying it
  const fillBox = () => {
    const ref = nextRef.current;
    nextRef.current += 1;
    send(fillCommand(ref));
  };
  // sends the Box tool's box as a copy, and a paste at the held spot, each with a fresh ref; the client
  // answers with copy_done or fill_done carrying it
  const copyBox = () => {
    const ref = nextRef.current;
    nextRef.current += 1;
    send(copyCommand(ref));
  };
  // saves the clipboard as a template: the client answers template_saved with the ref, or refuses it (the banner)
  const saveTemplate = (form: TemplateForm) => {
    const ref = nextRef.current;
    nextRef.current += 1;
    send(saveTemplateCommand(ref, form));
  };
  const pasteNow = () => {
    const ref = nextRef.current;
    nextRef.current += 1;
    send(pasteCommand(ref));
  };
  // the Paste tool's options: the page's own, set here and sent before the click so the outline follows them
  const pickPaste = (paste: PasteMode) => {
    setTools((prev) => ({ ...prev, paste }));
    send(pasteModeCommand(paste));
  };

  // the Node tool is hidden in Basic, so leaving Advanced while it is active puts the Select tool back
  const changeMode = (m: Mode) => {
    setMode(m);
    if (m === "basic" && tool === "node") pickTool("select");
  };

  const rows = sortedRows(entities);
  const isAdvanced = canAdvanced && mode === "advanced";
  // the advanced panels: a selected Spawn, Objective or Settings entity shows its own; a panel
  // opened by a button shows when nothing is selected; anything else shows the Inspector
  const selectedRow = selected === null ? undefined : entities.rows.get(selected);
  const selectedKind = selectedRow ? kindOf(selectedRow.component) : undefined;
  let panel: PanelKind | undefined;
  if (isAdvanced) {
    if (selectedKind === undefined) panel = panelOpen;
    else if (selectedKind === "Spawn" || selectedKind === "Objective" || selectedKind === "Settings") panel = selectedKind;
  }
  // a selected row is the one edited (a world may have several spawns); a button edits the first
  const panelRow = <K extends PanelKind>(kind: K): RowOf<K> | undefined =>
    selectedRow !== undefined && kind in selectedRow.component ? (selectedRow as RowOf<K>) : rowOfKind(entities, kind);
  // the Add node form shows when a button opened it and nothing is selected
  const showNode = isAdvanced && nodeOpen && selectedKind === undefined;
  const showBiome = isAdvanced && biomeOpen && !showNode && selectedKind === undefined;
  const showScripts = isAdvanced && scriptsOpen && selectedKind === undefined;
  const showTrigger = isAdvanced && triggerOpen && !showNode && !showBiome && selectedKind === undefined;
  // a selected trigger shows its inspector in Advanced only; Basic shows the generic one (the world
  // refuses a builder's trigger edits, so a builder has none to make here)
  const triggerRow = isAdvanced && selectedKind === "Trigger" ? (selectedRow as Row & { component: { Trigger: Trigger } }) : undefined;
  const spawnRow = panelRow("Spawn");
  const objectiveRow = panelRow("Objective");
  const settingsRow = panelRow("Settings");
  // a button opens its panel with nothing selected
  // the Add node form opens with nothing selected, in place of a button's panel
  const openBiome = () => {
    setPanelOpen(undefined);
    setNodeOpen(false);
    setBiomeOpen(true);
    setScriptsOpen(false);
    setTriggerOpen(false);
    setSelected(null);
    send({ type: "select", entity: null });
  };
  const openScripts = () => {
    setPanelOpen(undefined);
    setNodeOpen(false);
    setBiomeOpen(false);
    setTriggerOpen(false);
    setScriptsOpen(true);
    setSelected(null);
    send({ type: "select", entity: null });
  };
  const openTrigger = () => {
    setPanelOpen(undefined);
    setNodeOpen(false);
    setBiomeOpen(false);
    setScriptsOpen(false);
    setTriggerOpen(true);
    setSelected(null);
    send({ type: "select", entity: null });
  };
  const openNode = () => {
    setPanelOpen(undefined);
    setBiomeOpen(false);
    setNodeOpen(true);
    setScriptsOpen(false);
    setTriggerOpen(false);
    setSelected(null);
    send({ type: "select", entity: null });
  };
  const openPanel = (kind: PanelKind) => {
    setNodeOpen(false);
    setScriptsOpen(false);
    setTriggerOpen(false);
    setPanelOpen(kind);
    setSelected(null);
    send({ type: "select", entity: null });
  };
  const closePanel = () => setPanelOpen(undefined);

  return (
    <Stack gap={0} mih="100dvh" style={{ maxWidth: "100%", overflowX: "hidden" }}>
      <EditorHeader
        world={world?.name ?? "…"}
        mode={canAdvanced ? mode : "basic"}
        onMode={changeMode}
        canAdvanced={canAdvanced}
        players={presence.players}
        up={presence.up}
        history={history}
        onUndo={() => send({ type: "undo" })}
        onRedo={() => send({ type: "redo" })}
        slice={tools.slice}
        onSlice={pickSlice}
        view={tools.view}
        onView={pickView}
        playing={tools.playing}
        onPlay={pickPlay}
      />
      {notice && (
        <Alert color="ember" role="alert" mx="sm" withCloseButton onClose={() => setNotice(undefined)}>
          {notice}
        </Alert>
      )}
      {refusal && (
        <Alert color="ember" role="alert" mx="sm" withCloseButton onClose={() => setRefusal(undefined)}>
          {refusal}
        </Alert>
      )}
      {error && ready && (
        <Alert color="ember" role="alert" mx="sm">
          The client reported an error: {error}
        </Alert>
      )}
      <Flex direction={{ base: "column", md: "row" }} flex={1} style={{ minHeight: 0 }}>
        <ToolRail
          active={tool}
          onTool={pickTool}
          advanced={canAdvanced && mode === "advanced"}
          palette={palette}
          block={block}
          onBlock={pickBlock}
          prop={prop}
          onProp={pickProp}
          catalogue={catalogue}
          fillMode={tools.fillMode}
          replaceFrom={tools.replaceFrom}
          onFillMode={pickFillMode}
          brush={tools.brush}
          onBrush={pickBrush}
          hasClip={tools.clip !== null}
        />
        <Box flex={1} mih={420} pos="relative" style={{ minWidth: 0 }}>
          <canvas
            id={CANVAS}
            ref={canvas}
            tabIndex={0}
            aria-label="The world being edited"
            style={{ position: "absolute", inset: 0, width: "100%", height: "100%", display: "block", outline: "none", background: "#070d1c" }}
          />
          {spot && ready && world && (
            <Box pos="absolute" top={8} right={8} w="min(340px, calc(100% - 16px))" style={{ zIndex: 1, maxHeight: "calc(100% - 16px)", overflowY: "auto" }}>
              <NewPortal
                key={spot.id}
                spot={spot.spot}
                level={world.id}
                advanced={canAdvanced && mode === "advanced"}
                worlds={worlds}
                items={items}
                itemsError={itemsError}
                edits={edits}
                submit={submit}
                retry={retry}
                forget={forget}
                onClose={closeSpot}
              />
            </Box>
          )}
          {propSpot && ready && world && (
            <Box pos="absolute" top={8} right={8} w="min(340px, calc(100% - 16px))" style={{ zIndex: 1, maxHeight: "calc(100% - 16px)", overflowY: "auto" }}>
              <PlaceProp
                key={propSpot.id}
                spot={propSpot.spot}
                name={propNameOf(propBytes(propSpot.spot.prop), catalogue.entries ?? [])}
                advanced={canAdvanced && mode === "advanced"}
                edits={edits}
                submit={submit}
                retry={retry}
                forget={forget}
                onClose={closePropSpot}
              />
            </Box>
          )}
          {!ready && (
            <Center pos="absolute" inset={0} bg="#070d1c" aria-live="polite">
              <Stack align="center" gap="xs" w="min(360px, 80vw)">
                <Text c="moon.5">{error ?? status}</Text>
                {error && (
                  <Text component="a" href="/" fz="sm">
                    Back to the start
                  </Text>
                )}
              </Stack>
            </Center>
          )}
        </Box>
        {panel ? (
          <Stack gap="xs" p="sm" w={{ base: "100%", md: 280 }} style={{ flexShrink: 0 }}>
            {/* a panel opened by a button closes with its Close; one opened by a selected entity does not */}
            {panel === "Spawn" && (
              <SpawnPanel
                key={spawnRow?.entity ?? "new"}
                row={spawnRow}
                spot={spot?.spot}
                edits={edits}
                submit={submit}
                retry={retry}
                forget={forget}
                onClose={selectedKind === undefined ? closePanel : undefined}
              />
            )}
            {panel === "Objective" && (
              <ObjectivePanel
                key={objectiveRow?.entity ?? "new"}
                row={objectiveRow}
                spot={spot?.spot}
                edits={edits}
                submit={submit}
                retry={retry}
                forget={forget}
                onClose={selectedKind === undefined ? closePanel : undefined}
              />
            )}
            {panel === "Settings" && (
              <SettingsPanel
                key={settingsRow?.entity ?? "new"}
                row={settingsRow}
                palette={palette}
                edits={edits}
                submit={submit}
                retry={retry}
                forget={forget}
                onClose={selectedKind === undefined ? closePanel : undefined}
              />
            )}
            {panel === "Settings" && world && <GeneratorPreview world={world.id} />}
          </Stack>
        ) : showBiome ? (
          <Stack gap="xs" p="sm" w={{ base: "100%", md: 280 }} style={{ flexShrink: 0 }}>
            <NewBiomePaint
              spot={spot?.spot}
              edits={edits}
              submit={submit}
              retry={retry}
              forget={forget}
              onClose={closeBiome}
            />
          </Stack>
        ) : showScripts ? (
          <Stack gap="xs" p="sm" w={{ base: "100%", md: 360 }} style={{ flexShrink: 0 }}>
            <ScriptsPanel result={scriptResult} onKept={keepScript} send={send} onClose={closeScripts} />
          </Stack>
        ) : showTrigger ? (
          <Stack gap="xs" p="sm" w={{ base: "100%", md: 360 }} style={{ flexShrink: 0 }}>
            <NewTrigger
              picked={picked}
              kept={kept}
              edits={edits}
              submit={submit}
              retry={retry}
              forget={forget}
              onClose={closeTrigger}
            />
          </Stack>
        ) : triggerRow ? (
          <Stack gap="xs" p="sm" w={{ base: "100%", md: 360 }} style={{ flexShrink: 0 }}>
            <TriggerInspector
              key={triggerRow.entity}
              row={triggerRow}
              picked={picked}
              kept={kept}
              edits={edits}
              submit={submit}
              retry={retry}
              forget={forget}
            />
          </Stack>
        ) : showNode ? (
          <Stack gap="xs" p="sm" w={{ base: "100%", md: 280 }} style={{ flexShrink: 0 }}>
            <NewNode
              spot={spot?.spot}
              edits={edits}
              submit={submit}
              retry={retry}
              forget={forget}
              onClose={closeNode}
            />
          </Stack>
        ) : (
          <Inspector
            row={selectedRow}
            nodePreview={nodePreview}
            catalogue={catalogue.entries ?? []}
            advanced={isAdvanced}
            worlds={worlds}
            items={items}
            itemsError={itemsError}
            edits={edits}
            submit={submit}
            retry={retry}
            forget={forget}
            tool={tool}
            box={tools.box}
            lastFill={tools.lastFill}
            onFill={fillBox}
            clip={tools.clip}
            onCopy={copyBox}
            templateSaved={tools.templateSaved}
            onSaveTemplate={saveTemplate}
            paste={tools.paste}
            onPasteMode={pickPaste}
            onPaste={pasteNow}
          />
        )}
      </Flex>
      {isAdvanced && (
        <Group px="sm" pt="xs" gap="xs">
          <Button size="xs" variant="default" onClick={() => openPanel("Settings")}>
            World settings
          </Button>
          {!objectiveRow && (
            <Button size="xs" variant="default" onClick={() => openPanel("Objective")}>
              Add objective
            </Button>
          )}
          {!spawnRow && (
            <Button size="xs" variant="default" onClick={() => openPanel("Spawn")}>
              Add spawn
            </Button>
          )}
          <Button size="xs" variant="default" onClick={openNode}>
            Add node
          </Button>
          <Button size="xs" variant="default" onClick={openBiome}>
            Paint biome
          </Button>
          <Button size="xs" variant="default" onClick={openScripts}>
            Scripts
          </Button>
          <Button size="xs" variant="default" onClick={openTrigger}>
            Add trigger
          </Button>
        </Group>
      )}
      <EntityList rows={rows} catalogue={catalogue.entries ?? []} selected={selected} onError={setNotice} />
    </Stack>
  );
}
