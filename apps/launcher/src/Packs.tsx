// The Packs tab: add a resource pack from a zip, see what is installed, and remove packs. The file
// dialog is opened by Rust (add_pack); the zip is checked and unpacked there. Which packs a
// installation uses is set on the Installations tab (Profiles.tsx).

import { Badge, Button, Group, Paper, Stack, Text, Title } from "@mantine/core";
import { useState } from "react";
import { addPack, listPacks, packNote, removePack, type PackInfo, type Profiles } from "./api";

interface Props {
  packs: PackInfo[];
  /** The game's protocol on the selected profile's channel; null when it is not known. */
  protocol: number | null;
  /** The game is running: a pack cannot be removed meanwhile. */
  running: boolean;
  onPacks: (packs: PackInfo[]) => void;
  /** Removing a pack changes the profiles. */
  onBook: (book: Profiles) => void;
  onError: (message: string | null) => void;
}

export function Packs({ packs, protocol, running, onPacks, onBook, onError }: Props) {
  const [busy, setBusy] = useState(false);

  async function add() {
    setBusy(true);
    onError(null);
    try {
      // null means the dialog was closed without a choice
      if ((await addPack()) !== null) onPacks(await listPacks());
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function remove(pack: PackInfo) {
    setBusy(true);
    onError(null);
    try {
      onBook(await removePack(pack.hash));
      onPacks(await listPacks());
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
            Resource packs
          </Title>
          <Button onClick={add} loading={busy} disabled={busy}>
            Add a pack
          </Button>
        </Group>
        <Text size="sm" c="dimmed">
          A resource pack is a zip that replaces block tiles, ambience sounds or fonts. The launcher checks it before it
          unpacks it, and refuses anything else. Turn a pack on for an installation in Installations.
        </Text>
        {!packs.some((pack) => pack.builtin) && (
          <Text size="sm" c="dimmed">
            The default packs come with the game; they show here once a version is installed.
          </Text>
        )}
        {!packs.some((pack) => !pack.builtin) && <Text size="sm">You have not added any packs.</Text>}
        {packs.map((pack) => {
          const note = packNote(pack, protocol);
          return (
            <Group key={pack.hash} justify="space-between" wrap="nowrap">
              <div>
                <Group gap="xs">
                  <Text fw={600}>{pack.name}</Text>
                  {pack.builtin && <Badge variant="light">Default</Badge>}
                </Group>
                <Text size="sm" c="dimmed">
                  {pack.id} {pack.version}
                </Text>
                {pack.builtin && <Text size="sm" c="dimmed">Comes with the game; always on.</Text>}
                {note && (
                  <Text size="sm" c="ember">
                    {note}
                  </Text>
                )}
              </div>
              {!pack.builtin && (
                <Button variant="default" onClick={() => remove(pack)} disabled={busy || running}>
                  Remove
                </Button>
              )}
            </Group>
          );
        })}
        {running && <Text size="sm">Close the game to remove a pack.</Text>}
      </Stack>
    </Paper>
  );
}
