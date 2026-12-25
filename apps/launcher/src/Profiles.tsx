// The Installations tab: edit an installation (its name, channel, world, game folder, and the
// collections it turns on, in order) and save it. Below the form is the Collections section
// (Collections.tsx): every collection, installed or offered by the directory. An installation is a saved profile. Its
// graphics (detail, far settings, the intro) are not here: they are the game folder's settings.toml,
// edited under Settings · Graphics & detail, and the line above the form links there. Rust checks
// every field again; a refusal comes back as the error shown here. Delete asks first (Confirm.tsx).

import { ActionIcon, Anchor, Button, Checkbox, Group, NativeSelect, Paper, Select, Stack, Text, TextInput, Title } from "@mantine/core";
import { useEffect, useRef, useState } from "react";
import { Collections } from "./Collections";
import { Confirm } from "./Confirm";
import {
  CHANNELS,
  deleteProfile,
  moveItem,
  newProfile,
  packNote,
  saveProfile,
  type PackInfo,
  type Profile,
  type Profiles as Book,
} from "./api";

interface Props {
  book: Book;
  packs: PackInfo[];
  protocol: number | null;
  running: boolean;
  onBook: (book: Book) => void;
  /** The installed collections changed (the Collections section below). Optional: a no-op when not given. */
  onPacks?: (packs: PackInfo[]) => void;
  onError: (message: string | null) => void;
  /** Opens Settings · Graphics & detail. */
  onGraphics: () => void;
  /** Steam mode: Steam holds the version, so an installation has no channel to pick. */
  steamMode?: boolean;
  /** Whether the Installations tab is showing; the Collections section reads the directory's list when it is. */
  active?: boolean;
}

export function Profiles({ book, packs, protocol, running, onBook, onPacks = () => {}, onError, onGraphics, steamMode = false, active = true }: Props) {
  // "" is an installation that is not saved yet.
  const [editing, setEditing] = useState(book.selected);
  const [draft, setDraft] = useState<Profile>(() => book.profiles.find((p) => p.id === book.selected) ?? newProfile());
  const [busy, setBusy] = useState(false);
  // Delete was pressed: the question is open.
  const [asking, setAsking] = useState(false);

  // Follows the saved installation when the one being edited changes on disk (a save, a delete, a removed
  // pack) or another one is picked here, but not when only the list around it changes (picking an
  // installation on the Play tab must not throw away a half-made edit).
  const synced = useRef<string>("");
  useEffect(() => {
    const saved = book.profiles.find((p) => p.id === editing);
    if (saved) {
      const key = `${editing}:${JSON.stringify(saved)}`;
      if (key !== synced.current) {
        synced.current = key;
        setDraft(saved);
      }
    } else if (editing !== "") setEditing(book.selected);
  }, [book, editing]);

  const p = draft;
  const set = (change: Partial<Profile>) => setDraft((d) => ({ ...d, ...change }));

  async function run(task: () => Promise<Book>, after?: (next: Book) => void) {
    setBusy(true);
    onError(null);
    try {
      const next = await task();
      onBook(next);
      after?.(next);
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const save = () =>
    run(
      () => saveProfile(p),
      (next) => {
        // A new installation is the last in the list; keep editing it under its new id.
        if (p.id === "") setEditing(next.profiles[next.profiles.length - 1]?.id ?? next.selected);
      },
    );

  const remove = () =>
    run(
      () => deleteProfile(p.id),
      (next) => setEditing(next.selected),
    );

  // The default packs are always on, so they are not offered as toggles. Enabled packs first, in
  // order, then the rest. A hash with no installed pack is not shown.
  const toggles = packs.filter((k) => !k.builtin);
  const enabled = p.packs.map((h) => toggles.find((k) => k.hash === h)).filter((k): k is PackInfo => k !== undefined);
  const others = toggles.filter((k) => !p.packs.includes(k.hash));

  return (
    <Paper>
      <Confirm
        opened={asking}
        title="Delete this installation?"
        confirm="Delete"
        onCancel={() => setAsking(false)}
        onConfirm={() => {
          setAsking(false);
          void remove();
        }}
      >
        {p.name} is removed from the list, with its channel, world and packs. The game and the files in its game folder
        stay.
      </Confirm>
      <Stack>
        <Group justify="space-between">
          <Title order={2} size="h4">
            Installations
          </Title>
          <Group>
            <Select
              aria-label="Installation to edit"
              value={editing === "" ? null : editing}
              placeholder="New installation"
              data={book.profiles.map((k) => ({ value: k.id, label: k.name }))}
              allowDeselect={false}
              onChange={(id) => id && setEditing(id)}
              w={200}
            />
            <Button
              variant="default"
              onClick={() => {
                setEditing("");
                setDraft(newProfile());
              }}
            >
              New
            </Button>
          </Group>
        </Group>

        <Text size="sm">
          Graphics are in{" "}
          <Anchor component="button" type="button" size="sm" onClick={onGraphics}>
            Settings · Graphics & detail
          </Anchor>
          .
        </Text>

        <TextInput label="Name" value={p.name} maxLength={40} onChange={(e) => set({ name: e.currentTarget.value })} />
        {!steamMode && (
          <NativeSelect label="Channel" value={p.channel} data={CHANNELS.includes(p.channel) ? CHANNELS : [...CHANNELS, p.channel]} onChange={(e) => set({ channel: e.currentTarget.value })} />
        )}
        <TextInput
          label="World"
          description="A ws:// or wss:// address. Empty uses the game's own default. When you are signed in, the game sends your launch token to this world, so use only worlds you trust, and wss:// where you can."
          value={p.world ?? ""}
          maxLength={256}
          onChange={(e) => set({ world: e.currentTarget.value.trim() || null })}
        />
        <TextInput
          label="Game folder"
          description="An absolute path. Empty uses your own Vox folder."
          value={p.game_dir ?? ""}
          maxLength={1024}
          onChange={(e) => set({ game_dir: e.currentTarget.value.trim() || null })}
        />

        <Stack gap="xs">
          <Text size="sm" fw={500}>
            Collections in this installation
          </Text>
          {toggles.length === 0 && (
            <Text size="sm" c="dimmed">
              No collections are installed. Add one below.
            </Text>
          )}
          {enabled.map((pack, i) => (
            <Group key={pack.hash} wrap="nowrap">
              <Checkbox
                checked
                label={`${i + 1}. ${pack.name}`}
                description={packNote(pack, protocol) ?? undefined}
                onChange={() => set({ packs: p.packs.filter((h) => h !== pack.hash) })}
              />
              <ActionIcon variant="default" aria-label="Move up" disabled={i === 0} onClick={() => set({ packs: moveItem(p.packs, i, -1) })}>
                ↑
              </ActionIcon>
              <ActionIcon
                variant="default"
                aria-label="Move down"
                disabled={i === enabled.length - 1}
                onClick={() => set({ packs: moveItem(p.packs, i, 1) })}
              >
                ↓
              </ActionIcon>
            </Group>
          ))}
          {others.map((pack) => (
            <Checkbox
              key={pack.hash}
              checked={false}
              label={pack.name}
              description={packNote(pack, protocol) ?? undefined}
              onChange={() => set({ packs: [...p.packs, pack.hash] })}
            />
          ))}
          {enabled.length > 1 && (
            <Text size="sm" c="dimmed">
              The game reads the last pack first, so a later pack wins where two replace the same file.
            </Text>
          )}
        </Stack>

        <Group>
          <Button onClick={save} loading={busy} disabled={busy || p.name.trim() === ""}>
            Save
          </Button>
          <Button variant="default" onClick={() => setAsking(true)} disabled={busy || p.id === "" || book.profiles.length < 2}>
            Delete
          </Button>
          {running && <Text size="sm">Changes apply the next time you start the game.</Text>}
        </Group>

        <Collections packs={packs} protocol={protocol} running={running} onPacks={onPacks} onBook={onBook} onError={onError} active={active} inInstallations />
      </Stack>
    </Paper>
  );
}
