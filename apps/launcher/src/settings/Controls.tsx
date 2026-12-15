// Controls (mock 4): the bindings table (action, keyboard and mouse, gamepad, Change), with the
// All / Moving / Building / Talking filter, and the Look and Gamepad cards bound to controls.json's
// settings. An action with no entry uses the game's own inputs; that is kept as it was.

import { Button, Group, NativeSelect, SegmentedControl, Stack, Switch, Table, Text } from "@mantine/core";
import { useState, type ReactNode } from "react";
import { ACTIONS, MOUSE_NAMES, PAD_NAMES, inputLabel, withInput, withoutInput } from "../api";
import { withKeyboard, withPad, withoutAction, withoutAllActions, type Draft } from "./draft";
import { Card, Head, Row, SliderValue, useTwoColumns } from "./parts";

/**
 * The filter's groups. The page's own grouping of the game's actions; an action in none of them
 * shows under All only.
 */
const GROUPS: Record<string, string[]> = {
  Moving: ["Forward", "Backward", "Left", "Right", "Jump", "Down", "Sprint", "Fly"],
  Building: ["Break", "Place", "Pick", "HotbarNext", "HotbarPrev", "Inventory", "QuickWheel", "BuildMode"],
  Talking: ["Chat", "PushToTalk", "VoiceChannel", "EmoteWheel"],
};

interface Props {
  draft: Draft;
  folder: string;
  edit: (change: (d: Draft) => Draft) => void;
  /** The action whose next key press is bound, if any. */
  capturing: string | null;
  onCapturing: (action: string | null) => void;
}

export function Controls({ draft, folder, edit, capturing, onCapturing }: Props) {
  const s = draft.settings;
  const [filter, setFilter] = useState("All");
  const actions = filter === "All" ? ACTIONS : ACTIONS.filter((a) => GROUPS[filter]?.includes(a));
  const feel = s.controls.settings;
  // In a narrow window the bindings table needs the whole width; the feel card goes under it.
  const twoColumns = useTwoColumns();
  const setFeel = (change: Partial<typeof feel>) =>
    edit((d) => ({ ...d, settings: { ...d.settings, controls: { ...d.settings.controls, settings: { ...feel, ...change } } } }));

  return (
    <Stack gap="md">
      <Head
        title="Controls"
        sub={`Saved to controls.json in ${folder}. Click Change, then press a key. Add mouse buttons and gamepad buttons with the selects in each row.`}
      />
      <div style={{ display: "grid", gridTemplateColumns: twoColumns ? "minmax(0, 1.6fr) minmax(0, 1fr)" : "minmax(0, 1fr)", gap: 16, alignItems: "start" }}>
        <Card
          title="Keyboard & mouse · Gamepad"
          aside={
            <SegmentedControl
              size="xs"
              aria-label="Filter"
              value={filter}
              onChange={setFilter}
              data={["All", "Moving", "Building", "Talking"].map((f) => ({ value: f, label: f }))}
            />
          }
        >
          <Table verticalSpacing="xs">
            <Table.Thead>
              <Table.Tr>
                <Table.Th>Action</Table.Th>
                <Table.Th>Keyboard and mouse</Table.Th>
                <Table.Th>Gamepad</Table.Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {actions.map((action) => (
                <Table.Tr key={action}>
                  <Table.Td>{action}</Table.Td>
                  <Table.Td>
                    <InputCell
                      inputs={s.controls.keyboard[action]}
                      onRemove={(input) => edit((d) => withKeyboard(d, action, (list) => withoutInput(list, input)))}
                      onDefault={() => edit((d) => withoutAction(d, "keyboard", action))}
                    >
                      <Button
                        size="compact-xs"
                        variant={capturing === action ? "filled" : "default"}
                        aria-label={capturing === action ? `Press a key for ${action}, or click to cancel` : `Add a key to ${action}`}
                        onClick={() => onCapturing(capturing === action ? null : action)}
                      >
                        {capturing === action ? "Press a key (click to cancel)" : "Add key"}
                      </Button>
                      <NativeSelect
                        size="xs"
                        aria-label={`Add a mouse button to ${action}`}
                        value=""
                        data={[{ value: "", label: "Add mouse" }, ...MOUSE_NAMES.map((n) => ({ value: n, label: n }))]}
                        onChange={(e) => {
                          const name = e.currentTarget.value;
                          if (name) edit((d) => withKeyboard(d, action, (list) => withInput(list, `mouse:${name}`)));
                        }}
                      />
                    </InputCell>
                  </Table.Td>
                  <Table.Td>
                    <InputCell
                      inputs={s.controls.gamepad[action]}
                      onRemove={(input) => edit((d) => withPad(d, action, (list) => withoutInput(list, input)))}
                      onDefault={() => edit((d) => withoutAction(d, "gamepad", action))}
                    >
                      <NativeSelect
                        size="xs"
                        aria-label={`Add a gamepad button to ${action}`}
                        value=""
                        data={[{ value: "", label: "Add button" }, ...PAD_NAMES.map((n) => ({ value: n, label: n }))]}
                        onChange={(e) => {
                          const name = e.currentTarget.value;
                          if (name) edit((d) => withPad(d, action, (list) => withInput(list, `pad:${name}`)));
                        }}
                      />
                    </InputCell>
                  </Table.Td>
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
        </Card>

        <Stack gap="md">
          <Card title="Look">
            <Row first stacked label="Mouse sensitivity" hint="As the game's own menu shows it">
              <SliderValue
                label="Mouse sensitivity"
                w={220}
                value={feel.mouse_look * 1000}
                min={0.5}
                max={20}
                step={0.1}
                show={(feel.mouse_look * 1000).toFixed(1)}
                onChange={(v) => setFeel({ mouse_look: Math.round(v * 10) / 10 / 1000 })}
              />
            </Row>
            <Row stacked label="Stick sensitivity" hint="As the game's own menu shows it">
              <SliderValue
                label="Stick sensitivity"
                w={220}
                value={feel.stick_look}
                min={0.4}
                max={8}
                step={0.1}
                show={feel.stick_look.toFixed(1)}
                onChange={(v) => setFeel({ stick_look: Math.round(v * 10) / 10 })}
              />
            </Row>
            <Row label="Invert Y">
              <Switch
                aria-label="Invert Y"
                checked={feel.invert_y}
                onChange={(e) => setFeel({ invert_y: e.currentTarget.checked })}
              />
            </Row>
            <Row stacked label="Dead zone" hint="Sticks: below this, nothing">
              <SliderValue
                label="Dead zone"
                w={220}
                value={feel.dead_zone}
                min={0.02}
                max={0.5}
                step={0.01}
                show={feel.dead_zone.toFixed(2)}
                onChange={(v) => setFeel({ dead_zone: Math.round(v * 100) / 100 })}
              />
            </Row>
          </Card>

          <Card title="Gamepad">
            <Row first label="Nintendo confirm" hint="A on the right confirms">
              <Switch
                aria-label="Nintendo confirm"
                checked={feel.nintendo_confirm}
                onChange={(e) => setFeel({ nintendo_confirm: e.currentTarget.checked })}
              />
            </Row>
          </Card>

          <Group>
            <Button variant="default" onClick={() => edit(withoutAllActions)}>
              Use the game's own
            </Button>
          </Group>
        </Stack>
      </div>
    </Stack>
  );
}

/** One action's inputs on one device: each can be cleared; `children` are the ways to add one. */
function InputCell({
  inputs,
  onRemove,
  onDefault,
  children,
}: {
  inputs: string[] | undefined;
  onRemove: (input: string) => void;
  onDefault: () => void;
  children: ReactNode;
}) {
  return (
    <Stack gap={4}>
      {inputs === undefined ? (
        <Text size="xs" c="dimmed">
          the game's own
        </Text>
      ) : inputs.length === 0 ? (
        <Text size="xs" c="dimmed">
          none
        </Text>
      ) : (
        <Group gap={4}>
          {inputs.map((input) => (
            <Button key={input} size="compact-xs" variant="light" onClick={() => onRemove(input)} aria-label={`Clear ${inputLabel(input)}`}>
              {inputLabel(input)} ×
            </Button>
          ))}
        </Group>
      )}
      <Group gap={4}>
        {children}
        {inputs !== undefined && (
          <Button size="compact-xs" variant="subtle" onClick={onDefault}>
            Use the game's own
          </Button>
        )}
      </Group>
    </Stack>
  );
}
