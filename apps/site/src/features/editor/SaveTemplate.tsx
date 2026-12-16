// The Save as template form: the clipboard (the last copy) becomes a template a generator can place. The
// name and tags are what the pools pick by; the anchors are named points (a door, a road end, a corridor
// end, a spawn) in the template's own blocks, from its low corner. The server checks all of it.

import { Button, Group, NativeSelect, NumberInput, Stack, Text, TextInput } from "@mantine/core";
import { useState } from "react";
import type { TemplateAnchor } from "../../game/editor";
import { type TemplateForm, tagsOf, templateFormProblem } from "./state";

const GROUNDS = ["Pad the ground flat", "Terrace to its level", "Stilts down to the ground", "Leave the ground"];
const KINDS = ["Door", "Road end", "Corridor end", "Spawn"];
const FACINGS = ["North", "East", "South", "West"];

const blankAnchor = (): TemplateAnchor => ({ name: "door", kind: 0, at: [0, 1, 0], facing: 2 });

export function SaveTemplate({
  size,
  saved,
  onSave,
}: {
  /** the clipboard's size, which bounds where an anchor may stand */
  size: [number, number, number];
  saved: boolean;
  onSave: (form: TemplateForm) => void;
}) {
  const [name, setName] = useState("");
  const [tags, setTags] = useState("");
  const [ground, setGround] = useState(0);
  const [anchors, setAnchors] = useState<TemplateAnchor[]>([]);
  const form: TemplateForm = { name, tags: tagsOf(tags), ground, anchors };
  const problem = templateFormProblem(form);
  const setAnchor = (i: number, patch: Partial<TemplateAnchor>) =>
    setAnchors((a) => a.map((x, j) => (j === i ? { ...x, ...patch } : x)));
  return (
    <Stack gap="xs" aria-label="Save as template">
      <Text fz="sm" fw={600}>
        Save as template
      </Text>
      <TextInput size="xs" label="Name" value={name} onChange={(e) => setName(e.currentTarget.value)} placeholder="market_stall" />
      <TextInput size="xs" label="Tags" value={tags} onChange={(e) => setTags(e.currentTarget.value)} placeholder="town_shop, town_house" description="The pools it joins, as a generator asks for them" />
      <NativeSelect size="xs" label="Ground" data={GROUNDS.map((g, i) => ({ value: String(i), label: g }))} value={String(ground)} onChange={(e) => setGround(Number(e.currentTarget.value))} />
      {anchors.map((a, i) => (
        <Stack key={i} gap={4}>
          <Group gap="xs" wrap="nowrap">
            <TextInput size="xs" aria-label={`Anchor ${i + 1} name`} value={a.name} onChange={(e) => setAnchor(i, { name: e.currentTarget.value })} />
            <NativeSelect size="xs" aria-label={`Anchor ${i + 1} kind`} data={KINDS.map((k, j) => ({ value: String(j), label: k }))} value={String(a.kind)} onChange={(e) => setAnchor(i, { kind: Number(e.currentTarget.value) })} />
            <NativeSelect size="xs" aria-label={`Anchor ${i + 1} facing`} data={FACINGS.map((k, j) => ({ value: String(j), label: k }))} value={String(a.facing)} onChange={(e) => setAnchor(i, { facing: Number(e.currentTarget.value) })} />
          </Group>
          <Group gap="xs" wrap="nowrap">
            {(["x", "y", "z"] as const).map((axis, k) => (
              <NumberInput
                key={axis}
                size="xs"
                aria-label={`Anchor ${i + 1} ${axis}`}
                min={0}
                max={Math.max(0, (size[k] ?? 1) - 1)}
                allowDecimal={false}
                value={a.at[k]}
                onChange={(v) => setAnchor(i, { at: a.at.map((c, j) => (j === k ? Math.trunc(Number(v) || 0) : c)) as [number, number, number] })}
              />
            ))}
            <Button size="compact-xs" variant="subtle" onClick={() => setAnchors((l) => l.filter((_, j) => j !== i))}>
              Remove
            </Button>
          </Group>
        </Stack>
      ))}
      <Group gap="xs">
        <Button size="compact-sm" variant="default" disabled={anchors.length >= 32} onClick={() => setAnchors((l) => [...l, blankAnchor()])}>
          Add anchor
        </Button>
        <Button size="compact-sm" disabled={problem !== null} onClick={() => onSave(form)}>
          Save
        </Button>
      </Group>
      {problem !== null && name !== "" && (
        <Text c="ember" fz="xs">
          {problem}
        </Text>
      )}
      {saved && (
        <Text fz="sm" aria-live="polite">
          Saved. A generator on this host can place it.
        </Text>
      )}
    </Stack>
  );
}
