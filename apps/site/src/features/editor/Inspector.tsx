// The right column: a selected portal or prop gets its form, and a node its form in Advanced; any
// other entity shows its raw data.

import { Button, Code, Group, SegmentedControl, Stack, Switch, Text } from "@mantine/core";
import type { Item, WorldEntry } from "../../api/types";
import type { Command, NodePreview, Tool } from "../../game/editor";
import { BiomePaintInspector } from "./BiomePaint";
import { NodeInspector } from "./NodeInspector";
import { PortalInspector } from "./PortalInspector";
import { PropInspector } from "./PropInspector";
import { SaveTemplate } from "./SaveTemplate";
import {
  BLOCK_M,
  type BoxSpan,
  boxSize,
  type Edits,
  type FillDone,
  type TemplateForm,
  labelOf,
  type PropEntry,
  type PasteMode,
  propNameOf,
  type Row,
  type ToolState,
  turnedSize,
} from "./state";

interface Props {
  row: Row | undefined;
  /** the client's preview of the selected node, if it has sent one */
  nodePreview?: NodePreview;
  /** the catalogue's props, for a prop's name */
  catalogue: readonly PropEntry[];
  advanced: boolean;
  worlds: readonly WorldEntry[];
  items: readonly Item[];
  itemsError?: string;
  edits: Edits;
  submit: (make: (ref: number) => Command) => number;
  retry: (ref: number) => void;
  forget: (ref: number) => void;
  /** the active tool: the Box tool shows the box */
  tool: Tool;
  box: BoxSpan | null;
  /** the last box fill the client finished, if any */
  lastFill: FillDone | null;
  /** sends the box as a fill */
  onFill: () => void;
  /** the clipboard from the last copy, if any */
  clip: { size: [number, number, number]; solid: number } | null;
  /** sends the box as a copy */
  onCopy: () => void;
  /** whether the world answered the last template save */
  templateSaved: boolean;
  /** sends the clipboard as a template */
  onSaveTemplate: (form: TemplateForm) => void;
  /** the Paste tool's options, and the setters that send them */
  paste: PasteMode;
  onPasteMode: (paste: PasteMode) => void;
  /** sends a paste at the held spot */
  onPaste: () => void;
}

/** The Box tool's box: its size, its cells, why the rules refuse it (if they do), and the Fill and Copy buttons. */
function BoxSection({
  box,
  lastFill,
  onFill,
  clip,
  onCopy,
}: {
  box: BoxSpan | null;
  lastFill: FillDone | null;
  onFill: () => void;
  clip: ToolState["clip"];
  onCopy: () => void;
}) {
  const filled = lastFill && (
    <Text fz="sm" aria-live="polite">
      {`Filled: ${lastFill.changed} changed, ${lastFill.left} left`}
    </Text>
  );
  const copied = clip && (
    <Text fz="sm" aria-live="polite">
      {`Copied: ${clip.size[0]} × ${clip.size[1]} × ${clip.size[2]}, ${clip.solid} solid`}
    </Text>
  );
  if (box === null) {
    return (
      <Stack gap="xs">
        <Text c="moon.5" fz="sm">
          Press on a block face and drag to mark a box.
        </Text>
        {filled}
        {copied}
      </Stack>
    );
  }
  const [w, h, d] = boxSize(box);
  return (
    <Stack gap="xs">
      <Text fz="sm">
        {`${w} × ${h} × ${d} blocks (${w * BLOCK_M} m × ${h * BLOCK_M} m × ${d * BLOCK_M} m)`}
      </Text>
      <Text fz="sm">{box.cells} cells</Text>
      {box.why !== null && (
        <Text c="ember" fz="sm">
          {box.why}
        </Text>
      )}
      <Group gap="xs">
        <Button size="sm" onClick={onFill} disabled={box.why !== null}>
          Fill
        </Button>
        {/* not gated on box.why: a builder may copy open ground that a fill would refuse; the server judges it */}
        <Button size="sm" variant="default" onClick={onCopy}>
          Copy
        </Button>
      </Group>
      {filled}
      {copied}
    </Stack>
  );
}

/** The Paste tool's section: the clipboard's size after the turn, the options, Paste now, and what the
 *  last paste wrote (it shares `lastFill` with the box fill). */
function PasteSection({
  clip,
  paste,
  lastFill,
  onPasteMode,
  onPaste,
}: {
  clip: ToolState["clip"];
  paste: PasteMode;
  lastFill: FillDone | null;
  onPasteMode: (paste: PasteMode) => void;
  onPaste: () => void;
}) {
  if (clip === null) {
    return (
      <Text c="moon.5" fz="sm">
        Copy a box first.
      </Text>
    );
  }
  const [w, h, d] = turnedSize(clip.size, paste.turn);
  const pasted = lastFill && (
    <Text fz="sm" aria-live="polite">
      {`Pasted: ${lastFill.changed} changed, ${lastFill.left} left`}
    </Text>
  );
  return (
    <Stack gap="xs">
      <Text fz="sm">{`Clipboard: ${w} × ${h} × ${d} blocks, ${clip.solid} solid`}</Text>
      <SegmentedControl
        size="xs"
        fullWidth
        aria-label="Turn"
        value={String(paste.turn)}
        onChange={(v) => onPasteMode({ ...paste, turn: Number(v) as PasteMode["turn"] })}
        data={[
          { label: "0°", value: "0" },
          { label: "90°", value: "1" },
          { label: "180°", value: "2" },
          { label: "270°", value: "3" },
        ]}
      />
      <Switch
        size="xs"
        label="Mirror"
        checked={paste.mirror}
        onChange={(e) => onPasteMode({ ...paste, mirror: e.currentTarget.checked })}
      />
      <Switch
        size="xs"
        label="Paste air"
        checked={paste.air}
        onChange={(e) => onPasteMode({ ...paste, air: e.currentTarget.checked })}
      />
      <Button size="sm" onClick={onPaste}>
        Paste now
      </Button>
      {pasted}
    </Stack>
  );
}

export function Inspector({
  row,
  nodePreview,
  catalogue,
  advanced,
  worlds,
  items,
  itemsError,
  edits,
  submit,
  retry,
  forget,
  tool,
  box,
  lastFill,
  onFill,
  clip,
  onCopy,
  templateSaved,
  onSaveTemplate,
  paste,
  onPasteMode,
  onPaste,
}: Props) {
  return (
    <Stack gap="xs" p="sm" w={{ base: "100%", md: 280 }} style={{ flexShrink: 0 }}>
      <Text fw={700} fz="sm">
        Inspector
      </Text>
      {tool === "box" && <BoxSection box={box} lastFill={lastFill} onFill={onFill} clip={clip} onCopy={onCopy} />}
      {tool === "box" && clip !== null && <SaveTemplate size={clip.size} saved={templateSaved} onSave={onSaveTemplate} />}
      {tool === "paste" && (
        <PasteSection clip={clip} paste={paste} lastFill={lastFill} onPasteMode={onPasteMode} onPaste={onPaste} />
      )}
      {row && "Portal" in row.component ? (
        <PortalInspector
          key={row.entity}
          entity={row.entity}
          seq={row.seq}
          portal={row.component.Portal}
          advanced={advanced}
          worlds={worlds}
          items={items}
          itemsError={itemsError}
          edits={edits}
          submit={submit}
          retry={retry}
          forget={forget}
        />
      ) : row && "Prop" in row.component ? (
        <PropInspector
          key={row.entity}
          entity={row.entity}
          seq={row.seq}
          prop={row.component.Prop}
          name={propNameOf(row.component.Prop.prop, catalogue)}
          advanced={advanced}
          edits={edits}
          submit={submit}
          retry={retry}
          forget={forget}
        />
      ) : row && "Node" in row.component && advanced ? (
        <NodeInspector
          key={row.entity}
          entity={row.entity}
          seq={row.seq}
          node={row.component.Node}
          blocks={nodePreview?.node === row.entity ? (nodePreview.blocks ?? undefined) : undefined}
          tooBig={nodePreview?.node === row.entity && nodePreview.tooBig}
          edits={edits}
          submit={submit}
          retry={retry}
          forget={forget}
        />
      ) : row && "BiomePaint" in row.component && advanced ? (
        <BiomePaintInspector
          key={row.entity}
          entity={row.entity}
          seq={row.seq}
          paint={row.component.BiomePaint}
          edits={edits}
          submit={submit}
          retry={retry}
          forget={forget}
        />
      ) : row ? (
        <>
          <Text fz="sm">{labelOf(row, catalogue)}</Text>
          <Code block fz="xs">
            {JSON.stringify(row.component, null, 2)}
          </Code>
        </>
      ) : (
        <Text c="moon.5" fz="sm">
          Select something in the world or in the list below.
        </Text>
      )}
    </Stack>
  );
}
