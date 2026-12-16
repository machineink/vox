// The top bar: the world's name, the Basic/Advanced switch (only for those who may use it),
// Undo and Redo (of your own changes; the client keeps them and says when there is nothing to
// undo), and whether the link to the world is up, with who else is here.

import { Badge, Button, Group, NumberInput, SegmentedControl, Switch, Text } from "@mantine/core";
import { useEffect, useState } from "react";
import type { ViewChoice } from "../../game/editor";
import { ConfirmButton } from "./ConfirmButton";
import { type History, historyButtons } from "./state";

export type Mode = "basic" | "advanced";

/** The slice's layer range: whole layers, as the client takes them. */
const SLICE_MIN = -100000;
const SLICE_MAX = 100000;

/** The slice layer field. It holds its text as typed, and sends the layer on blur or Enter, not on
 *  every keystroke (each send is a command to the client). An out-of-range or blank entry is put back
 *  to the layer the client has. */
function SliceLayer({ slice, onSlice }: { slice: number | null; onSlice: (top: number) => void }) {
  const [draft, setDraft] = useState(slice === null ? "" : String(slice));
  // the client's own layer (its key presses, or the Switch) replaces what was typed
  useEffect(() => {
    setDraft(slice === null ? "" : String(slice));
  }, [slice]);
  const commit = () => {
    const n = Number(draft.trim());
    if (draft.trim() !== "" && Number.isInteger(n) && n >= SLICE_MIN && n <= SLICE_MAX && n !== slice) {
      onSlice(n);
    } else {
      setDraft(slice === null ? "" : String(slice));
    }
  };
  return (
    <NumberInput
      size="xs"
      w={90}
      aria-label="Slice layer"
      disabled={slice === null}
      allowDecimal={false}
      allowNegative
      min={SLICE_MIN}
      max={SLICE_MAX}
      // no clamping as the field loses focus: an out-of-range entry is put back by commit, not moved
      clampBehavior="none"
      value={draft}
      onChange={(v) => setDraft(String(v))}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit();
      }}
    />
  );
}

interface Props {
  world: string;
  mode: Mode;
  onMode: (m: Mode) => void;
  /** whether this account may use Advanced controls in this world */
  canAdvanced: boolean;
  /** the other players' names (the client's list, already cleaned) */
  players: string[];
  /** the link to the world: null until the client has said */
  up: boolean | null;
  /** the undo and redo depths and whether the next step on each is a paid portal */
  history: History;
  onUndo: () => void;
  onRedo: () => void;
  /** the layer slice's top layer, or null when it is off */
  slice: number | null;
  onSlice: (top: number | null) => void;
  view: ViewChoice;
  onView: (mode: ViewChoice) => void;
  /** play mode: the controls drive the body, not the editor's camera */
  playing: boolean;
  onPlay: (on: boolean) => void;
}

export function EditorHeader({
  world,
  mode,
  onMode,
  canAdvanced,
  players,
  up,
  history,
  onUndo,
  onRedo,
  slice,
  onSlice,
  view,
  onView,
  playing,
  onPlay,
}: Props) {
  const buttons = historyButtons(history, up);
  return (
    <Group justify="space-between" wrap="wrap" px="md" py="sm" gap="sm">
      <Group gap="sm" wrap="wrap">
        <Text fw={700} fz="lg">
          {world}
        </Text>
        {canAdvanced ? (
          <SegmentedControl
            size="xs"
            value={mode}
            onChange={(v) => onMode(v as Mode)}
            data={[
              { label: "Basic", value: "basic" },
              { label: "Advanced", value: "advanced" },
            ]}
          />
        ) : (
          <Text c="moon.5" fz="sm">
            Basic
          </Text>
        )}
      </Group>
      <Group gap="xs" wrap="wrap">
        {/* the slice is off until its switch is on; its layer is typed in only then */}
        <Switch
          size="xs"
          label="Slice"
          checked={slice !== null}
          onChange={(e) => onSlice(e.currentTarget.checked ? 0 : null)}
        />
        <SliceLayer slice={slice} onSlice={onSlice} />
        <SegmentedControl
          size="xs"
          value={view}
          onChange={(v) => onView(v as ViewChoice)}
          data={[
            { label: "Orbit", value: "orbit" },
            { label: "Plan", value: "plan" },
          ]}
        />
        <Button size="xs" variant={playing ? "filled" : "default"} aria-pressed={playing} onClick={() => onPlay(!playing)}>
          {playing ? "Edit" : "Play"}
        </Button>
      </Group>
      <Group gap="xs">
        {/* empty with nothing to take, and both wait for the link. A paid portal asks first: putting one
            back is a new purchase, and taking one back is refunded only in its first minute. */}
        {buttons.undo.kind !== null ? (
          <ConfirmButton size="xs" label="Undo" confirmLabel="Undo" kind={buttons.undo.kind} disabled={!buttons.undo.enabled} onConfirm={onUndo} shortcut="undo" />
        ) : (
          <Button size="xs" variant="default" onClick={onUndo} disabled={!buttons.undo.enabled}>
            Undo
          </Button>
        )}
        {buttons.redo.kind !== null ? (
          <ConfirmButton size="xs" label="Redo" confirmLabel="Redo" kind={buttons.redo.kind} disabled={!buttons.redo.enabled} onConfirm={onRedo} shortcut="redo" />
        ) : (
          <Button size="xs" variant="default" onClick={onRedo} disabled={!buttons.redo.enabled}>
            Redo
          </Button>
        )}
        {up === false ? (
          <Badge color="ember" variant="light" aria-live="polite">
            offline — reconnecting
          </Badge>
        ) : up === null ? (
          <Badge color="gray" variant="light" aria-live="polite">
            connecting…
          </Badge>
        ) : (
          <Badge
            color="amber"
            variant="light"
            aria-live="polite"
            title={players.length > 0 ? players.join(", ") : "No one else is here"}
          >
            ● live · {players.length} here
          </Badge>
        )}
      </Group>
    </Group>
  );
}
