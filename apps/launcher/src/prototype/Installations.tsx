// The prototype's Installations tab with Collections folded in (docs/design/wearable-outfits.md,
// section 5.3): pick an installation on the left; on the right its settings and the collections it
// turns on, in order; below, every collection you have and the ones the directory offers.

import { ActionIcon, Badge, Button, Checkbox, Divider, Group, NavLink, Paper, Select, SimpleGrid, Stack, Text, TextInput, Title } from "@mantine/core";
import { useState } from "react";
import { COLLECTIONS, INSTALLATIONS, type CollectionInfo, type Installation } from "./data";

export function Installations() {
  const [book, setBook] = useState<Installation[]>(INSTALLATIONS);
  const [sel, setSel] = useState("main");
  const [cols, setCols] = useState<CollectionInfo[]>(COLLECTIONS);
  const inst = book.find((b) => b.id === sel) ?? book[0]!;
  const installed = cols.filter((c) => c.installed);

  const setInst = (f: (i: Installation) => Installation) => setBook((b) => b.map((x) => (x.id === inst.id ? f(x) : x)));
  const toggle = (id: string) => setInst((i) => ({ ...i, collections: i.collections.includes(id) ? i.collections.filter((c) => c !== id) : [...i.collections, id] }));
  const move = (id: string, by: number) =>
    setInst((i) => {
      const l = [...i.collections];
      const at = l.indexOf(id);
      const to = at + by;
      if (at < 0 || to < 0 || to >= l.length) return i;
      [l[at], l[to]] = [l[to]!, l[at]!];
      return { ...i, collections: l };
    });
  // in the installation's order first, then the rest
  const ordered = [...inst.collections.map((id) => installed.find((c) => c.id === id)).filter((c): c is CollectionInfo => !!c), ...installed.filter((c) => !inst.collections.includes(c.id))];

  return (
    <Group align="flex-start" gap="xl" wrap="nowrap" p="xl">
      <Stack w={230} gap={4}>
        <Text size="xs" c="dimmed" tt="uppercase" fw={700}>
          Installations
        </Text>
        {book.map((b) => (
          <NavLink key={b.id} component="button" active={b.id === sel} label={b.name} description={`${b.channel} · ${b.collections.length} collections`} onClick={() => setSel(b.id)} style={{ borderRadius: 10 }} />
        ))}
        <Button variant="default" size="xs" mt="xs">
          New installation
        </Button>
      </Stack>

      <Stack style={{ flex: 1, minWidth: 0 }} gap="lg">
        <Paper p="lg">
          <Group justify="space-between" mb="sm">
            <Title order={3}>{inst.name}</Title>
            <Group gap="xs">
              <Button variant="default" size="xs">
                Delete
              </Button>
              <Button size="xs">Save</Button>
            </Group>
          </Group>
          <SimpleGrid cols={3}>
            <TextInput label="Name" value={inst.name} onChange={(e) => setInst((i) => ({ ...i, name: e.currentTarget.value }))} />
            <Select label="Channel" data={["stable", "beta", "nightly"]} value={inst.channel} onChange={(v) => v && setInst((i) => ({ ...i, channel: v }))} />
            <TextInput label="First world" value={inst.world} readOnly />
          </SimpleGrid>
          <Text size="xs" c="dimmed" mt="xs">
            Graphics are in Settings · Graphics & detail.
          </Text>

          <Divider my="md" label="Collections in this installation" labelPosition="left" />
          <Text size="xs" c="dimmed" mb="xs">
            Turned on here, top first: a higher one wins where two change the same thing. Worlds never need these; they only change how things look and sound for you.
          </Text>
          <Stack gap={6}>
            {ordered.map((c) => {
              const on = inst.collections.includes(c.id);
              return (
                <Group key={c.id} justify="space-between" wrap="nowrap" p="xs" style={{ borderRadius: 8, border: "1px solid var(--vox-edge)" }}>
                  <Checkbox checked={on} onChange={() => toggle(c.id)} label={<Text fw={600}>{c.name}</Text>} description={c.parts.join(", ")} />
                  <Group gap={4}>
                    <ActionIcon variant="subtle" disabled={!on} aria-label={`Move ${c.name} up`} onClick={() => move(c.id, -1)}>
                      ↑
                    </ActionIcon>
                    <ActionIcon variant="subtle" disabled={!on} aria-label={`Move ${c.name} down`} onClick={() => move(c.id, 1)}>
                      ↓
                    </ActionIcon>
                  </Group>
                </Group>
              );
            })}
          </Stack>
        </Paper>

        <Paper p="lg">
          <Group justify="space-between" mb="sm">
            <div>
              <Title order={3}>Collections</Title>
              <Text size="xs" c="dimmed">
                Hats, clothes, characters, emotes, tiles and sounds. Installed once, turned on per installation above.
              </Text>
            </div>
            <Button variant="default" size="xs">
              Add tiles or sounds from a file…
            </Button>
          </Group>
          <SimpleGrid cols={2} spacing="sm">
            {cols.map((c) => (
              <Paper key={c.id} withBorder p="sm">
                <Group justify="space-between" align="flex-start" wrap="nowrap">
                  <div>
                    <Group gap={6}>
                      <Text fw={700}>{c.name}</Text>
                      {c.season && (
                        <Badge size="xs" color="teal" variant="light">
                          {c.season}
                        </Badge>
                      )}
                    </Group>
                    <Text size="xs" c="dimmed">
                      by {c.by} · version {c.version}
                    </Text>
                  </div>
                  {c.installed ? (
                    <Group gap={4} wrap="nowrap">
                      {c.update && (
                        <Button size="compact-xs" onClick={() => setCols((l) => l.map((x) => (x.id === c.id ? { ...x, version: c.update!, update: undefined } : x)))}>
                          Update to {c.update}
                        </Button>
                      )}
                      <Button size="compact-xs" variant="default" onClick={() => setCols((l) => l.map((x) => (x.id === c.id ? { ...x, installed: false } : x)))}>
                        Remove
                      </Button>
                    </Group>
                  ) : (
                    <Button size="compact-xs" onClick={() => (setCols((l) => l.map((x) => (x.id === c.id ? { ...x, installed: true } : x))), setInst((i) => ({ ...i, collections: [...i.collections, c.id] })))}>
                      Install
                    </Button>
                  )}
                </Group>
                <Text size="sm" mt={6}>
                  {c.about}
                </Text>
              </Paper>
            ))}
          </SimpleGrid>
        </Paper>
      </Stack>
    </Group>
  );
}
