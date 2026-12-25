// The Collections section of the Installations tab (under the installation's own form, in
// Profiles.tsx): what you have installed, and the collections the directory offers (hats, clothes,
// characters, emotes). Install adds a collection to the library; Update swaps an older version for
// the newer one. A zip of tiles, ambience sounds or fonts can still be added from a file (add_pack);
// the rest comes from the directory, where it is looked at first. Turning a collection on for an
// installation, and in what order, is done above it, in Profiles.tsx.

import { Badge, Button, Group, Paper, Stack, Text, Title } from "@mantine/core";
import { useEffect, useState } from "react";
import {
  addPack,
  installCollection,
  listCollections,
  listPacks,
  packNote,
  removePack,
  type Collection,
  type PackInfo,
  type Profiles,
} from "./api";

interface Props {
  packs: PackInfo[];
  /** The game's protocol on the selected profile's channel; null when it is not known. */
  protocol: number | null;
  /** The game is running: a collection cannot be changed meanwhile. */
  running: boolean;
  onPacks: (packs: PackInfo[]) => void;
  /** Removing or installing changes the profiles. */
  onBook: (book: Profiles) => void;
  onError: (message: string | null) => void;
  /** Whether the tab is showing; the directory's list is read when it first is. */
  active?: boolean;
  /** Shown in Vox · Installations (above the form it points to); in Settings, it is a card of its own. */
  inInstallations?: boolean;
}

/** "3 items, 1 character, 3 emotes": what a collection carries, in plain words. */
export function carries(c: { items: number; characters: number; emotes: number }): string {
  const part = (n: number, one: string, many: string) => (n === 0 ? [] : [`${n} ${n === 1 ? one : many}`]);
  const all = [...part(c.items, "item", "items"), ...part(c.characters, "character", "characters"), ...part(c.emotes, "emote", "emotes")];
  return all.length > 0 ? all.join(", ") : "Tiles, sounds or fonts";
}

/** What the page offers to do with a collection the directory lists. */
export function action(offered: Collection, installed: readonly PackInfo[]): "installed" | "update" | "install" {
  if (installed.some((p) => p.hash === offered.blake3)) return "installed";
  if (installed.some((p) => p.id === offered.id)) return "update";
  return "install";
}

export function Collections({ packs, protocol, running, onPacks, onBook, onError, active = true, inInstallations = false }: Props) {
  const [busy, setBusy] = useState(false);
  const [offered, setOffered] = useState<Collection[] | null>(null);

  useEffect(() => {
    if (!active || offered !== null) return;
    listCollections()
      .then((r) => setOffered(r.collections))
      // the directory may be unreachable: the installed list still works
      .catch(() => setOffered([]));
  }, [active, offered]);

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

  async function install(c: Collection) {
    setBusy(true);
    onError(null);
    try {
      onPacks(await installCollection(c.blake3));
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

  const available = (offered ?? []).filter((c) => action(c, packs) !== "installed");
  const where = inInstallations ? "for an installation above" : "for an installation in Vox · Installations";
  const body = (
    <Stack>
      <Group justify="space-between">
        <Title order={2} size="h4">
          Collections
        </Title>
        <Button variant="default" onClick={add} loading={busy} disabled={busy}>
          Add tiles, sounds or fonts from a file
        </Button>
      </Group>
      <Text size="sm" c="dimmed">
        {`A collection adds hats, clothes, characters, emotes, tiles, sounds or fonts. Install one here, then turn it on ${where}. Wear what it adds on the Character page.`}
      </Text>

      <Title order={3} size="h5">
        Available
      </Title>
      {offered === null && <Text size="sm">Looking for collections…</Text>}
      {offered !== null && available.length === 0 && <Text size="sm">Nothing new is available right now.</Text>}
      {available.map((c) => (
        <Group key={c.blake3} justify="space-between" wrap="nowrap">
          <div>
            <Group gap="xs">
              <Text fw={600}>{c.name}</Text>
              {c.season && <Badge variant="light">{c.season}</Badge>}
            </Group>
            <Text size="sm" c="dimmed">
              {c.id} {c.version} · {carries(c)}
            </Text>
          </div>
          <Button onClick={() => install(c)} disabled={busy || running}>
            {action(c, packs) === "update" ? "Update" : "Install"}
          </Button>
        </Group>
      ))}

      <Title order={3} size="h5">
        Installed
      </Title>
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
                {pack.season && <Badge variant="light">{pack.season}</Badge>}
              </Group>
              <Text size="sm" c="dimmed">
                {pack.id} {pack.version}
                {pack.looks && !pack.builtin ? ` · ${carries(pack.looks)}` : ""}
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
      {running && <Text size="sm">Close the game to change collections.</Text>}
    </Stack>
  );
  return inInstallations ? body : <Paper>{body}</Paper>;
}
