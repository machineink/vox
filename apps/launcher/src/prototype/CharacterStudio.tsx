// The prototype's Character page (docs/design/wearable-outfits.md, section 5): who you are, what
// you wear in six places, saved looks and the inventory, on one page, with fake data. The same
// page is drawn in the launcher's frame and in the website's (`frame`).

import {
  Alert,
  Badge,
  Box,
  Button,
  Chip,
  CloseButton,
  Group,
  Paper,
  ScrollArea,
  SegmentedControl,
  SimpleGrid,
  Stack,
  Switch,
  Tabs,
  Text,
  TextInput,
  Title,
  UnstyledButton,
} from "@mantine/core";
import { useMemo, useState } from "react";
import { BEINGS, LOOKS, SLOTS, WEARABLES, byId, type Being, type Look, type Slot, type Source, type Wearable, type Worn } from "./data";
import { Figure } from "./Figure";
import { Loadout } from "./Loadout";

export interface StudioStart {
  being?: string;
  tab?: string;
  slot?: Slot;
  worn?: Worn;
  back?: boolean;
}

const SHAPE_NAME = { standard: "Standard body", wide: "Wide body", peanut: "Peanut body" } as const;

function sourceName(s: Source): string {
  return s.kind === "vox" ? "Vox" : s.kind === "collection" ? s.name : "Earned";
}

function SourceBadge({ s }: { s: Source }) {
  const color = s.kind === "vox" ? "gray" : s.kind === "collection" ? "teal" : "grape";
  return (
    <Badge size="xs" variant="light" color={color}>
      {sourceName(s)}
    </Badge>
  );
}

const sameWorn = (a: Worn, b: Worn) => SLOTS.every(({ slot }) => a[slot] === b[slot]);

export function CharacterStudio({ frame, start = {} }: { frame: "launcher" | "site"; start?: StudioStart }) {
  const [beingId, setBeing] = useState(start.being ?? "cat_orange_tabby");
  const [worn, setWorn] = useState<Worn>(start.worn ?? { body: "chef", hat: "toque", neck: "neckerchief_red" });
  const [saved, setSaved] = useState<{ being: string; worn: Worn }>({ being: start.being ?? "cat_orange_tabby", worn: start.worn ?? { body: "chef", hat: "toque", neck: "neckerchief_red" } });
  const [tab, setTab] = useState<string>(start.tab ?? "wardrobe");
  const [slot, setSlot] = useState<Slot>(start.slot ?? "body");
  const [back, setBack] = useState(start.back ?? false);
  const [status, setStatus] = useState<string | null>(null);
  const [looks, setLooks] = useState<Look[]>(LOOKS);
  const being = BEINGS.find((b) => b.id === beingId) ?? BEINGS[0]!;
  const tryingOn = SLOTS.map(({ slot }) => byId(worn[slot])).filter((w): w is Wearable => !!w && !w.owned);
  const dirty = beingId !== saved.being || !sameWorn(worn, saved.worn);

  function wear(w: Wearable | null, s: Slot) {
    setStatus(null);
    setWorn((prev) => {
      const next = { ...prev };
      if (!w || prev[s] === w.id) delete next[s];
      else next[s] = w.id;
      return next;
    });
  }
  function wearSet(w: Wearable) {
    setStatus(null);
    setWorn((prev) => {
      const next = { ...prev, body: w.id };
      for (const id of w.set ?? []) {
        const piece = byId(id);
        if (piece) next[piece.slot] = id;
      }
      return next;
    });
  }

  const narrow = false;
  return (
    <>
    {/* the tabs across the top, as on the Vox page */}
    <Tabs value={tab} onChange={(v) => v && setTab(v)}>
      <Tabs.List px="xl" pt="xs">
        <Tabs.Tab value="who" fz="sm" fw={700} tt="uppercase">
          Who
        </Tabs.Tab>
        <Tabs.Tab value="wardrobe" fz="sm" fw={700} tt="uppercase">
          Wardrobe
        </Tabs.Tab>
        <Tabs.Tab value="inventory" fz="sm" fw={700} tt="uppercase">
          Inventory
        </Tabs.Tab>
      </Tabs.List>
    </Tabs>
    <Stack gap="lg" p="xl">
      <Group justify="space-between" align="flex-end">
        <div>
          <Title order={2}>{frame === "site" ? "Who are you in Vox?" : "Your character"}</Title>
          <Text c="dimmed" size="sm">
            Who you are and what you wear. Any outfit fits anyone: it is cut to their body. It goes with your account, so every game and the website show it.
          </Text>
        </div>
        <Group gap="sm">
          {status && (
            <Text size="sm" c="dimmed" role="status">
              {status}
            </Text>
          )}
          {dirty && (
            <Button variant="default" onClick={() => (setBeing(saved.being), setWorn(saved.worn), setStatus("Put back as saved."))}>
              Undo changes
            </Button>
          )}
          <Button
            disabled={!dirty || tryingOn.length > 0}
            onClick={() => {
              setSaved({ being: beingId, worn });
              setStatus("Saved. Your next game uses it.");
            }}
          >
            Save
          </Button>
        </Group>
      </Group>

      {tab === "inventory" ? (
        <Loadout being={being} worn={worn} onOpen={(s) => (setTab("wardrobe"), setSlot(s))} />
      ) : (
      <Group align="flex-start" gap="xl" wrap={narrow ? "wrap" : "nowrap"}>
        {/* ---- the preview, and what is worn */}
        <Paper p="lg" w={narrow ? "100%" : 360} miw={narrow ? undefined : 360} style={{ position: "sticky", top: 16 }}>
          <Stack gap="sm" align="stretch">
            <Group justify="space-between">
              <div>
                <Text fw={700} ff="heading" fz="lg">
                  {being.name}
                </Text>
                <Badge size="xs" variant="outline" color="gray">
                  {SHAPE_NAME[being.shape]}
                </Badge>
              </div>
              <SegmentedControl size="xs" value={back ? "back" : "front"} onChange={(v) => setBack(v === "back")} data={[{ value: "front", label: "Front" }, { value: "back", label: "Back" }]} />
            </Group>
            <Box
              style={{
                display: "flex",
                justifyContent: "center",
                padding: "12px 0",
                borderRadius: 12,
                background: "radial-gradient(ellipse at 50% 85%, rgba(255,181,71,0.16), rgba(15,21,36,0.6) 60%)",
              }}
            >
              <Figure being={being} worn={worn} size={narrow ? 220 : 240} back={back} />
            </Box>
            {tryingOn.length > 0 && (
              <Alert color="grape" variant="light" title="Trying on" p="xs">
                <Text size="xs">
                  You don't have {tryingOn.map((w) => w.name).join(" or ")} yet.{" "}
                  {[...new Set(tryingOn.map((w) => (w.source.kind === "earned" ? w.source.how : `It is in the ${sourceName(w.source)} collection`)))].join(". ")}. Take it off to save.
                </Text>
              </Alert>
            )}
            <Stack gap={2} role="list" aria-label="What you wear">
              {SLOTS.map(({ slot: s, name }) => {
                const w = byId(worn[s]);
                return (
                  <Group
                    key={s}
                    role="listitem"
                    justify="space-between"
                    wrap="nowrap"
                    px="xs"
                    py={4}
                    style={{ borderRadius: 8, background: s === slot && tab === "wardrobe" ? "rgba(255,181,71,0.10)" : undefined }}
                  >
                    <UnstyledButton style={{ flex: 1 }} onClick={() => (setTab("wardrobe"), setSlot(s))}>
                      <Group gap="xs" wrap="nowrap">
                        <Text size="xs" c="dimmed" w={52}>
                          {name}
                        </Text>
                        <Text size="sm" fw={w ? 600 : 400} c={w ? undefined : "dimmed"}>
                          {w ? w.name : "Nothing"}
                        </Text>
                        {w && !w.owned && (
                          <Badge size="xs" color="grape" variant="light">
                            trying on
                          </Badge>
                        )}
                      </Group>
                    </UnstyledButton>
                    {w && <CloseButton size="sm" aria-label={`Take off ${w.name}`} onClick={() => wear(null, s)} />}
                  </Group>
                );
              })}
            </Stack>
            <Box>
              <Group justify="space-between" mb={4}>
                <Text size="xs" c="dimmed" tt="uppercase" fw={700}>
                  Saved looks
                </Text>
                <Button
                  size="compact-xs"
                  variant="subtle"
                  onClick={() => {
                    setLooks((l) => [...l, { name: `Look ${l.length + 1}`, being: beingId, worn }]);
                    setStatus("Look saved.");
                  }}
                >
                  Save this look
                </Button>
              </Group>
              <Group gap={6}>
                {looks.map((l) => (
                  <Chip key={l.name} size="xs" checked={l.being === beingId && sameWorn(l.worn, worn)} onChange={() => (setBeing(l.being), setWorn(l.worn), setStatus(null))}>
                    {l.name}
                  </Chip>
                ))}
              </Group>
            </Box>
          </Stack>
        </Paper>

        {/* ---- who or wardrobe */}
        <Paper p="lg" style={{ flex: 1, minWidth: 0 }}>
          {tab === "who" ? (
            <Who being={being} worn={worn} onPick={(id) => (setBeing(id), setStatus(null))} cols={narrow ? 3 : 4} />
          ) : (
            <WardrobeGrid being={being} worn={worn} slot={slot} onSlot={setSlot} onWear={wear} onSet={wearSet} cols={narrow ? 3 : 4} />
          )}
        </Paper>
      </Group>
      )}
    </Stack>
    </>
  );
}

// ---------------------------------------------------------------------------------------- who

function Who({ being, worn, onPick, cols }: { being: Being; worn: Worn; onPick: (id: string) => void; cols: number }) {
  const [group, setGroup] = useState("all");
  const [q, setQ] = useState("");
  // a family is shown once: its first member stands for it
  const shown = useMemo(() => {
    const seen = new Set<string>();
    return BEINGS.filter((b) => {
      if (group !== "all" && b.group !== group) return false;
      if (q && !b.name.toLowerCase().includes(q.toLowerCase()) && !(b.family ?? "").toLowerCase().includes(q.toLowerCase())) return false;
      if (b.family) {
        if (seen.has(b.family)) return false;
        seen.add(b.family);
      }
      return true;
    });
  }, [group, q]);
  const family = being.family ? BEINGS.filter((b) => b.family === being.family) : [];
  return (
    <Stack>
      <Group justify="space-between">
        <SegmentedControl
          size="xs"
          value={group}
          onChange={setGroup}
          data={[
            { value: "all", label: "Everyone" },
            { value: "Main", label: "Vox's own" },
            { value: "Cast", label: "The cast" },
            { value: "Animals", label: "Animals" },
          ]}
        />
        <TextInput size="xs" placeholder="Find someone" value={q} onChange={(e) => setQ(e.currentTarget.value)} w={180} />
      </Group>
      <Text size="xs" c="dimmed">
        Each one is shown in what you wear now.
      </Text>
      <SimpleGrid cols={cols} spacing="sm">
        {shown.map((b) => {
          const chosen = b.family ? b.family === being.family : b.id === being.id;
          const shownAs = chosen && b.family ? being : b;
          return (
            <UnstyledButton key={b.id} onClick={() => onPick(b.family && chosen ? being.id : b.id)} aria-pressed={chosen}>
              <Paper p="xs" withBorder style={{ borderColor: chosen ? "var(--vox-amber)" : undefined, background: chosen ? "rgba(255,181,71,0.06)" : undefined }}>
                <Box style={{ display: "flex", justifyContent: "center" }}>
                  <Figure being={shownAs} worn={worn} size={84} />
                </Box>
                <Text size="sm" fw={600} ta="center" mt={4} truncate>
                  {b.family ?? b.name}
                </Text>
                <Text size="xs" c="dimmed" ta="center">
                  {b.family ? `${BEINGS.filter((x) => x.family === b.family).length} coats` : SHAPE_NAME[b.shape]}
                </Text>
              </Paper>
            </UnstyledButton>
          );
        })}
      </SimpleGrid>
      {family.length > 0 && (
        <Box>
          <Text size="xs" c="dimmed" tt="uppercase" fw={700} mb={6}>
            {being.family}: coat
          </Text>
          <Group gap={8}>
            {family.map((b) => (
              <UnstyledButton key={b.id} onClick={() => onPick(b.id)} aria-label={b.coat} aria-pressed={b.id === being.id}>
                <Stack gap={2} align="center">
                  <Box
                    w={34}
                    h={34}
                    style={{
                      borderRadius: 8,
                      background: `linear-gradient(135deg, ${b.skin} 60%, ${b.accent} 60%)`,
                      outline: b.id === being.id ? "2px solid var(--vox-amber)" : "1px solid var(--vox-edge)",
                      outlineOffset: 2,
                    }}
                  />
                  <Text size="10px" c={b.id === being.id ? undefined : "dimmed"}>
                    {b.coat}
                  </Text>
                </Stack>
              </UnstyledButton>
            ))}
          </Group>
        </Box>
      )}
    </Stack>
  );
}

// ----------------------------------------------------------------------------------- wardrobe

function WardrobeGrid(p: {
  being: Being;
  worn: Worn;
  slot: Slot;
  onSlot: (s: Slot) => void;
  onWear: (w: Wearable | null, s: Slot) => void;
  onSet: (w: Wearable) => void;
  cols: number;
}) {
  const [all, setAll] = useState(true);
  const [from, setFrom] = useState("any");
  const items = WEARABLES.filter((w) => w.slot === p.slot && (all || w.owned) && (from === "any" || sourceName(w.source) === from || (from === "Earned" && w.source.kind === "earned")));
  const current = byId(p.worn[p.slot]);
  const sources = ["any", ...new Set(WEARABLES.map((w) => sourceName(w.source)))];
  return (
    <Stack>
      <Group gap={6}>
        {SLOTS.map(({ slot, name }) => {
          const n = WEARABLES.filter((w) => w.slot === slot && w.owned).length;
          return (
            <Chip key={slot} checked={p.slot === slot} onChange={() => p.onSlot(slot)} size="sm">
              {name} · {n}
            </Chip>
          );
        })}
      </Group>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {SLOTS.find((s) => s.slot === p.slot)?.hint}. Click to try it on.
        </Text>
        <Group gap="md">
          <SegmentedControl size="xs" value={from} onChange={setFrom} data={sources.map((s) => ({ value: s, label: s === "any" ? "From anywhere" : s }))} />
          <Switch size="xs" label="Things you don't have" checked={all} onChange={(e) => setAll(e.currentTarget.checked)} />
        </Group>
      </Group>
      {current?.set && current.set.length > 0 && (
        <Alert variant="light" color="amber" p="xs">
          <Group justify="space-between">
            <Text size="sm">
              {current.name} comes with {current.set.map((id) => byId(id)?.name).join(" and ")}.
            </Text>
            <Button size="compact-sm" onClick={() => p.onSet(current)}>
              Wear the set
            </Button>
          </Group>
        </Alert>
      )}
      <ScrollArea.Autosize mah={560}>
        <SimpleGrid cols={p.cols} spacing="sm">
          <UnstyledButton onClick={() => p.onWear(null, p.slot)} aria-pressed={!current}>
            <Paper p="xs" withBorder h="100%" style={{ borderColor: !current ? "var(--vox-amber)" : undefined, display: "flex", alignItems: "center", justifyContent: "center", minHeight: 150 }}>
              <Text c="dimmed" size="sm">
                Nothing
              </Text>
            </Paper>
          </UnstyledButton>
          {items.map((w) => {
            const on = p.worn[p.slot] === w.id;
            return (
              <UnstyledButton key={w.id} onClick={() => p.onWear(w, p.slot)} aria-pressed={on}>
                <Paper
                  p="xs"
                  withBorder
                  style={{ borderColor: on ? "var(--vox-amber)" : undefined, background: on ? "rgba(255,181,71,0.06)" : undefined, opacity: w.owned ? 1 : 0.72 }}
                >
                  <Box style={{ display: "flex", justifyContent: "center", position: "relative" }}>
                    <Figure being={p.being} worn={{}} only={w.id} size={78} back={p.slot === "back"} />
                    {w.isNew && (
                      <Badge size="xs" color="amber" style={{ position: "absolute", top: 0, right: 0 }}>
                        New
                      </Badge>
                    )}
                  </Box>
                  <Text size="sm" fw={600} mt={4} truncate>
                    {w.name}
                  </Text>
                  <Group gap={4} justify="space-between">
                    <SourceBadge s={w.source} />
                    {!w.owned && (
                      <Text size="10px" c="grape.3">
                        🔒 not yet
                      </Text>
                    )}
                  </Group>
                </Paper>
              </UnstyledButton>
            );
          })}
        </SimpleGrid>
      </ScrollArea.Autosize>
    </Stack>
  );
}
