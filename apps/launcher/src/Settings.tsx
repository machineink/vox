// The game's section of the Settings page: the files the game keeps in a profile's game folder.
// Graphics (settings.toml), controls (controls.json: which inputs do what) and voice (voice.json).
// Rust checks every field again, refuses a save while the game runs, and the page shows its
// reason. The game saves these files too, so the page reads them again when the page is shown and
// when the game stops, and a save sends only the sections that were edited.

import { Alert, Button, Group, NativeSelect, NumberInput, Paper, Select, Stack, Switch, Table, Text, TextInput, Title } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  ACTIONS,
  DETAILS,
  FAR_KEYS,
  MOUSE_NAMES,
  PAD_NAMES,
  changedSections,
  farFromRows,
  getGameSettings,
  inputForKeyCode,
  inputLabel,
  saveGameSettings,
  settingsFarValueOk,
  withInput,
  withoutInput,
  type GameSettings,
  type LoadedSettings,
  type Profiles as Book,
} from "./api";

interface Props {
  book: Book;
  /** Whether the Settings page is the one shown. */
  active: boolean;
  running: boolean;
  onError: (message: string | null) => void;
}

/** The editor's copy: far settings as rows, so a half-typed row can exist. */
interface Draft {
  settings: GameSettings;
  far: [string, string][];
}

function draftOf(settings: GameSettings): Draft {
  return { settings, far: Object.entries(settings.graphics.far) };
}

/** The settings the draft stands for, as Rust takes and returns them. */
function settingsOf(draft: Draft): GameSettings {
  return { ...draft.settings, graphics: { ...draft.settings.graphics, far: farFromRows(draft.far) } };
}

/**
 * `draft` after a new read: a section the player edited stays as edited, the others take what the
 * files say now (the game may have saved them).
 */
function refreshed(draft: Draft, before: GameSettings, next: GameSettings): Draft {
  const edited = changedSections(settingsOf(draft), before);
  const merged = { ...next, ...edited };
  return { settings: merged, far: edited.graphics ? draft.far : Object.entries(merged.graphics.far) };
}

export function Settings({ book, active, running, onError }: Props) {
  const [profile, setProfile] = useState(book.selected);
  const [loaded, setLoaded] = useState<LoadedSettings | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  // The action whose next key press is bound, if any.
  const [capturing, setCapturing] = useState<string | null>(null);

  // A deleted profile falls back to the selected one.
  const id = book.profiles.some((p) => p.id === profile) ? profile : book.selected;
  const own = book.profiles.find((p) => p.id === id);

  // What the page shows came from this profile and folder; a newer read makes older answers stale.
  const shownKey = useRef("");
  const shown = useRef<LoadedSettings | null>(null);
  const latest = useRef(0);

  const read = useCallback(
    (profileId: string, key: string) => {
      const mine = ++latest.current;
      onError(null);
      getGameSettings(profileId)
        .then((next) => {
          if (mine !== latest.current) return;
          const before = shown.current;
          const sameFiles = shownKey.current === key && before !== null;
          shownKey.current = key;
          shown.current = next;
          setLoaded(next);
          // The same files again keep the player's edits; other files replace the draft.
          setDraft((d) => (d && sameFiles && before ? refreshed(d, before.settings, next.settings) : draftOf(next.settings)));
        })
        .catch((e: unknown) => {
          if (mine === latest.current) onError(String(e));
        });
    },
    [onError],
  );

  // Read when the page is shown, and again when the game stops (it may have saved the files) or the
  // profile or its game folder changes (the files are somewhere else then). Not while the game
  // runs, unless there is nothing to show yet.
  const folder = own?.game_dir ?? null;
  useEffect(() => {
    const key = `${id}\n${folder ?? ""}`;
    if (active && (!running || shownKey.current !== key)) read(id, key);
  }, [id, folder, active, running, read]);

  // While a binding waits, the next key press is the answer. The page does not act on it.
  useEffect(() => {
    if (capturing === null) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      // Enter on the Add key button repeats while held; that is not the player's answer.
      if (e.repeat) return;
      const input = inputForKeyCode(e.code);
      if (input === null) {
        onError(`The game has no name for the key ${e.code}. Pick another.`);
        return;
      }
      onError(null);
      setDraft((d) => d && withKeyboard(d, capturing, (list) => withInput(list, input)));
      setCapturing(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [capturing, onError]);

  if (!draft || !loaded) return <Paper><Text c="dimmed">Reading the settings.</Text></Paper>;

  const s = draft.settings;
  const changes = changedSections(settingsOf(draft), loaded.settings);
  const changed = Object.keys(changes).length > 0;
  const farBad = draft.far.some(([, value]) => !settingsFarValueOk(value));
  const setGraphics = (change: Partial<GameSettings["graphics"]>) =>
    setDraft((d) => d && { ...d, settings: { ...d.settings, graphics: { ...d.settings.graphics, ...change } } });
  const setVoice = (change: Partial<GameSettings["voice"]>) =>
    setDraft((d) => d && { ...d, settings: { ...d.settings, voice: { ...d.settings.voice, ...change } } });

  async function save() {
    if (!draft) return;
    setBusy(true);
    onError(null);
    try {
      const key = `${id}\n${folder ?? ""}`;
      const next = await saveGameSettings(id, changes);
      // Another profile may have been picked meanwhile; its read is the one to show.
      if (shownKey.current !== key) return;
      // A read that began before the save would show the files as they were.
      latest.current++;
      shown.current = next;
      setLoaded(next);
      setDraft(draftOf(next.settings));
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Paper>
      <Stack>
        <Group justify="space-between">
          <Title order={2} size="h4">
            Game settings
          </Title>
          <Select
            aria-label="Profile whose settings to edit"
            value={id}
            data={book.profiles.map((k) => ({ value: k.id, label: k.name }))}
            allowDeselect={false}
            onChange={(value) => value && setProfile(value)}
            w={200}
          />
        </Group>
        <Text size="sm" c="dimmed">
          The game keeps these in {loaded.folder}. They are the same files the game's own menus save.
        </Text>
        {loaded.problems.length > 0 && (
          <Alert color="ember" title="Some of the files were not read as they are">
            {loaded.problems.map((p) => (
              <Text key={p} size="sm">
                {p}
              </Text>
            ))}
          </Alert>
        )}
        {running && <Text size="sm">The game is running. Close it to save changes: it saves these files itself.</Text>}

        <Title order={3} size="h5">
          Graphics
        </Title>
        <Text size="sm" c="dimmed">
          A profile's own options win when you start the game from here: its detail, its far settings (key by key) and
          Play the intro turned off. This file fills in what the profile leaves out
          {own ? ` (${own.name}: detail ${own.detail ?? "automatic"}, ${Object.keys(own.far).length} far settings, intro ${own.intro ? "on" : "off"})` : ""}.
        </Text>
        <Select
          label="Detail"
          placeholder="Automatic"
          clearable
          value={s.graphics.detail}
          data={DETAILS}
          onChange={(value) => setGraphics({ detail: value })}
        />
        <Switch
          label="Play the intro"
          checked={s.graphics.intro !== false}
          // On again goes back to what the file said unless it said off, so the file is not given a value it did not have.
          onChange={(e) => setGraphics({ intro: e.currentTarget.checked ? (loaded.settings.graphics.intro === false ? true : loaded.settings.graphics.intro) : false })}
        />
        <Stack gap="xs">
          <Text size="sm" fw={500}>
            Far settings
          </Text>
          {draft.far.map(([key, value], i) => (
            <Group key={i} wrap="nowrap" align="flex-start">
              <NativeSelect
                aria-label="Setting"
                value={key}
                data={FAR_KEYS}
                onChange={(e) => {
                  const next = e.currentTarget.value;
                  setDraft((d) => d && { ...d, far: d.far.map((row, j) => (j === i ? [next, row[1]] : row)) });
                }}
              />
              <TextInput
                aria-label="Value"
                value={value}
                error={settingsFarValueOk(value) ? undefined : "1 to 16 letters, digits or dots"}
                onChange={(e) => {
                  const next = e.currentTarget.value;
                  setDraft((d) => d && { ...d, far: d.far.map((row, j) => (j === i ? [row[0], next] : row)) });
                }}
              />
              <Button variant="default" onClick={() => setDraft((d) => d && { ...d, far: d.far.filter((_, j) => j !== i) })}>
                Remove
              </Button>
            </Group>
          ))}
          <div>
            <Button variant="default" onClick={() => setDraft((d) => d && { ...d, far: [...d.far, [FAR_KEYS[0] ?? "far", "0"]] })}>
              Add a setting
            </Button>
          </div>
        </Stack>

        <Title order={3} size="h5">
          Controls
        </Title>
        <Text size="sm" c="dimmed">
          An action with no entry here uses the game's own inputs. Adding an input to an action replaces the game's own
          for that device. Use the game's own puts an action back to the game's inputs; clearing every input leaves it with none.
          Press Add key, then the key. A key the game has no name for is refused.
        </Text>
        <Table withRowBorders verticalSpacing="xs">
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Action</Table.Th>
              <Table.Th>Keyboard and mouse</Table.Th>
              <Table.Th>Gamepad</Table.Th>
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {ACTIONS.map((action) => (
              <Table.Tr key={action}>
                <Table.Td>{action}</Table.Td>
                <Table.Td>
                  <InputCell
                    inputs={s.controls.keyboard[action]}
                    onRemove={(input) => setDraft((d) => d && withKeyboard(d, action, (list) => withoutInput(list, input)))}
                    onDefault={() => setDraft((d) => d && withoutAction(d, "keyboard", action))}
                  >
                    <Button
                      size="compact-xs"
                      variant={capturing === action ? "filled" : "default"}
                      onClick={() => setCapturing(capturing === action ? null : action)}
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
                        if (name) setDraft((d) => d && withKeyboard(d, action, (list) => withInput(list, `mouse:${name}`)));
                      }}
                    />
                  </InputCell>
                </Table.Td>
                <Table.Td>
                  <InputCell
                    inputs={s.controls.gamepad[action]}
                    onRemove={(input) => setDraft((d) => d && withPad(d, action, (list) => withoutInput(list, input)))}
                    onDefault={() => setDraft((d) => d && withoutAction(d, "gamepad", action))}
                  >
                    <NativeSelect
                      size="xs"
                      aria-label={`Add a gamepad button to ${action}`}
                      value=""
                      data={[{ value: "", label: "Add button" }, ...PAD_NAMES.map((n) => ({ value: n, label: n }))]}
                      onChange={(e) => {
                        const name = e.currentTarget.value;
                        if (name) setDraft((d) => d && withPad(d, action, (list) => withInput(list, `pad:${name}`)));
                      }}
                    />
                  </InputCell>
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>

        <Title order={3} size="h5">
          Voice
        </Title>
        <Switch label="Voice chat on" checked={s.voice.enabled} onChange={(e) => setVoice({ enabled: e.currentTarget.checked })} />
        <Switch label="Push to talk" checked={s.voice.ptt} onChange={(e) => setVoice({ ptt: e.currentTarget.checked })} />
        <NativeSelect
          label="Channel"
          value={String(s.voice.channel)}
          data={[
            { value: "0", label: "Nearby" },
            { value: "1", label: "Raid party" },
          ]}
          onChange={(e) => setVoice({ channel: Number(e.currentTarget.value) })}
        />
        <Group grow align="flex-start">
          <NumberInput
            label="Microphone gain"
            description="0 to 4"
            min={0}
            max={4}
            step={0.1}
            decimalScale={2}
            value={s.voice.in_gain}
            onChange={(v) => typeof v === "number" && setVoice({ in_gain: v })}
          />
          <NumberInput
            label="Volume"
            description="0 to 1"
            min={0}
            max={1}
            step={0.05}
            decimalScale={2}
            value={s.voice.out_gain}
            onChange={(v) => typeof v === "number" && setVoice({ out_gain: v })}
          />
        </Group>
        <TextInput
          label="Microphone"
          description="Part of the device's name. Empty uses the system's default."
          value={s.voice.device_in ?? ""}
          maxLength={128}
          onChange={(e) => setVoice({ device_in: e.currentTarget.value || null })}
        />
        <TextInput
          label="Speakers"
          description="Part of the device's name. Empty uses the system's default."
          value={s.voice.device_out ?? ""}
          maxLength={128}
          onChange={(e) => setVoice({ device_out: e.currentTarget.value || null })}
        />

        <Group>
          <Button onClick={save} loading={busy} disabled={busy || running || !changed || farBad}>
            Save
          </Button>
          <Button
            variant="default"
            disabled={busy || !changed}
            onClick={() => {
              setCapturing(null);
              setDraft(draftOf(loaded.settings));
            }}
          >
            Revert
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
}

function withKeyboard(d: Draft, action: string, change: (list: string[] | undefined) => string[]): Draft {
  const keyboard = { ...d.settings.controls.keyboard, [action]: change(d.settings.controls.keyboard[action]) };
  return { ...d, settings: { ...d.settings, controls: { ...d.settings.controls, keyboard } } };
}

function withPad(d: Draft, action: string, change: (list: string[] | undefined) => string[]): Draft {
  const gamepad = { ...d.settings.controls.gamepad, [action]: change(d.settings.controls.gamepad[action]) };
  return { ...d, settings: { ...d.settings, controls: { ...d.settings.controls, gamepad } } };
}

/** `d` with the action's entry for one device deleted, so the game's own inputs stand again. */
function withoutAction(d: Draft, device: "keyboard" | "gamepad", action: string): Draft {
  const table = { ...d.settings.controls[device] };
  delete table[action];
  return { ...d, settings: { ...d.settings, controls: { ...d.settings.controls, [device]: table } } };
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
  children: React.ReactNode;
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
