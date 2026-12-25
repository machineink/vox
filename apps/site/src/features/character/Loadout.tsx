// The Character page's Inventory tab (docs/design/wearable-outfits.md, section 6): a loadout. On
// the left what the account holds (coins, deeds, portal keys, banners, trophies), filtered as the
// old Inventory page filtered it; in the middle you, with the six places you wear things laid round
// you, the hand and the belt; on the right the bag the worlds keep, in slots. Things are dragged (or
// picked, then placed) between the bag, the hand and the belt; Save arrangement sends it to the
// world's host, which checks it again (vox-server's bag.rs). Ported from the launcher's Loadout.tsx.

import { Alert, Badge, Box, Button, Grid, Group, Paper, Progress, Select, SimpleGrid, Stack, Text, TextInput, Title, UnstyledButton } from "@mantine/core";
import { useMemo, useState, type DragEvent, type ReactNode } from "react";
import { messageOf, api } from "../../api/client";
import type { Bag, BagItem, Inventory, Item, Slot } from "../../api/types";
import { Glyph } from "../../components/Glyph";
import { KINDS, art, inKind, shown, sub, type Filter, type Sort } from "../inventory/model";
import { at, firstFree, layoutOf, move, sameLayout, samePlace, worth, type Place } from "./bag";

/** The six places something is worn, in the order they are shown (ADR 0022). */
export const SLOTS: [Slot, string][] = [
  ["body", "Outfit"],
  ["hat", "Head"],
  ["face", "Face"],
  ["neck", "Neck"],
  ["back", "Back"],
  ["hand", "Hand"],
];

// one colour a group, so a bag reads at a glance
const GROUP_COLOUR: Record<string, string> = {
  tool: "#5b7fb8",
  food: "#c9893a",
  crop: "#6a9a4a",
  fruit: "#c8504a",
  animal: "#b8a890",
  material: "#8a8f99",
  valuable: "#e0b030",
  seed: "#8ab45a",
  household: "#a07ab8",
};

function Tile({ item, size = 60, selected, label }: { item: BagItem | null; size?: number; selected?: boolean; label?: string }) {
  const c = item ? (GROUP_COLOUR[item.group] ?? "#666666") : "";
  return (
    <Box
      w={size}
      maw="100%"
      h={size}
      p={4}
      style={{
        borderRadius: 8,
        border: selected ? "2px solid var(--vox-amber)" : "1px solid var(--vox-veil)",
        background: item ? `linear-gradient(160deg, ${c}33, rgba(255,255,255,0.03))` : "rgba(255,255,255,0.015)",
        display: "flex",
        flexDirection: "column",
        justifyContent: "space-between",
        position: "relative",
      }}
    >
      {item ? (
        <>
          <Box w={10} h={10} style={{ borderRadius: 2, background: c }} />
          <Text fz={10} lh={1.1} fw={600}>
            {item.name}
          </Text>
          {item.count > 1 && (
            <Text fz={11} fw={700} style={{ position: "absolute", top: 3, right: 6 }}>
              {item.count}
            </Text>
          )}
        </>
      ) : (
        label && (
          <Text fz={10} c="moon.5" ta="center" m="auto">
            {label}
          </Text>
        )
      )}
    </Box>
  );
}

interface Props {
  /** what the account holds and the bag, as read when the tab opened */
  inv: Inventory;
  /** worn item names by place, for the six places round you */
  wearing: Partial<Record<Slot, string>>;
  /** you, drawn (the turntable) */
  you: ReactNode;
  /** a place round you was pressed: open it in the Wardrobe */
  onOpen: (slot: Slot) => void;
  /** a holding was pressed: the page shows what it is */
  onPick: (item: Item) => void;
}

export function Loadout({ inv, wearing, you, onOpen, onPick }: Props) {
  const items = inv.items;
  const [bag, setBag] = useState<Bag | null>(inv.bag ?? null);
  const [saved, setSaved] = useState<Bag | null>(inv.bag ?? null);
  const [picked, setPicked] = useState<Place | null>(null);
  const [filter, setFilter] = useState<Filter>({ kind: "", world: "", q: "", sort: "new" });
  const [moveNote, setMoveNote] = useState<string | null>(null);
  const [saveNote, setSaveNote] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const set = (f: Partial<Filter>) => setFilter((old) => ({ ...old, ...f }));
  const worlds = useMemo(() => {
    const seen = new Map<string, string>();
    for (const i of items) if (i.world) seen.set(i.world, i.world_name ?? i.world);
    return [...seen].map(([value, label]) => ({ value, label }));
  }, [items]);
  const visible = useMemo(() => shown(items, filter), [items, filter]);
  const dirty = !!bag && !!saved && !sameLayout(bag, saved);

  function go(from: Place, to: Place) {
    if (!bag) return;
    const r = move(bag, from, to);
    if ("refused" in r) setMoveNote(r.refused);
    else {
      setBag(r.bag);
      setMoveNote(null);
    }
    setPicked(null);
  }
  const press = (pl: Place) => () => {
    if (!bag) return;
    if (picked && !samePlace(picked, pl)) return go(picked, pl);
    setPicked(picked || !at(bag, pl) ? null : pl);
  };
  const drag = (pl: Place) => ({ draggable: true, onDragStart: (e: DragEvent) => e.dataTransfer.setData("text/plain", JSON.stringify(pl)) });
  const drop = (pl: Place) => ({
    onDragOver: (e: DragEvent) => e.preventDefault(),
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      try {
        go(JSON.parse(e.dataTransfer.getData("text/plain")) as Place, pl);
      } catch {
        // not one of ours
      }
    },
  });
  const sel = bag && picked ? at(bag, picked) : null;

  async function save() {
    if (!bag) return;
    setSaving(true);
    setSaveNote(null);
    try {
      const now = await api<Bag>("/api/inventory/bag", "PUT", layoutOf(bag));
      setBag(now);
      setSaved(now);
      setSaveNote("Saved.");
    } catch (err) {
      setSaveNote(messageOf(err));
    } finally {
      setSaving(false);
    }
  }

  const place = (slot: Slot) => {
    const name = SLOTS.find(([s]) => s === slot)?.[1] ?? slot;
    const w = wearing[slot];
    return (
      <UnstyledButton key={slot} onClick={() => onOpen(slot)} aria-label={`${name}: ${w ?? "nothing"}`}>
        <Paper withBorder p={6} w={124} style={{ background: w ? "rgba(255,181,71,0.06)" : undefined }}>
          <Text fz={10} c="moon.5" tt="uppercase" fw={700}>
            {name}
          </Text>
          <Text fz="xs" fw={w ? 600 : 400} c={w ? undefined : "moon.5"} truncate>
            {w ?? "Nothing"}
          </Text>
        </Paper>
      </UnstyledButton>
    );
  };

  return (
    <Stack gap="md">
      <Grid gap="lg">
        <Grid.Col span={{ base: 12, lg: 3 }}>
          <Paper p="md" component="section" aria-labelledby="holdings-h">
            <Title order={3} fz="h5" id="holdings-h">
              Holdings
            </Title>
            <Text size="xs" c="moon.5" mb="sm">
              Kept by your account, in every world.
            </Text>
            <Group gap={4} mb="sm" role="group" aria-label="What to show">
              {KINDS.map(([k, label]) => {
                const n = items.filter((i) => inKind(i, k)).length;
                if (k && !n && k !== "deed") return null;
                const on = filter.kind === k;
                return (
                  <Button key={k || "all"} size="compact-xs" variant={on ? "filled" : "light"} color={on ? "amber" : "gray"} aria-pressed={on} onClick={() => set({ kind: k })}>
                    {label} · {n}
                  </Button>
                );
              })}
            </Group>
            <Stack gap="xs" mb="sm">
              <Select label="World" data={[{ value: "", label: "Every world" }, ...worlds]} value={filter.world} onChange={(v) => set({ world: v ?? "" })} allowDeselect={false} />
              <TextInput label="Find" type="search" placeholder="By name" value={filter.q} onChange={(e) => set({ q: e.currentTarget.value })} />
              <Select
                label="Order"
                data={[
                  { value: "new", label: "Newest first" },
                  { value: "name", label: "By name" },
                  { value: "kind", label: "By kind" },
                ]}
                value={filter.sort}
                onChange={(v) => set({ sort: (v ?? "new") as Sort })}
                allowDeselect={false}
              />
            </Stack>
            {visible.length ? (
              <Stack gap={6}>
                {visible.map((i) => (
                  <UnstyledButton
                    key={i.id}
                    onClick={() => onPick(i)}
                    p="xs"
                    style={{ borderRadius: 12, border: "1px solid var(--vox-veil)", background: "rgba(255,255,255,0.04)" }}
                  >
                    <Group gap="sm" wrap="nowrap">
                      <Glyph kind={art(i)} authority={i.code === "AUTH"} size={36} />
                      <div style={{ minWidth: 0 }}>
                        <Text fw={700} fz="sm" lh={1.2} lineClamp={2}>
                          {i.name}
                        </Text>
                        <Text fz="xs" c="moon.5" lineClamp={1}>
                          {sub(i)}
                        </Text>
                      </div>
                    </Group>
                  </UnstyledButton>
                ))}
              </Stack>
            ) : (
              <Text c="moon.5" size="sm">
                {filter.kind === "deed" && !filter.q ? "No plots yet. Claim one under Feats, below." : "Nothing here matches."}
              </Text>
            )}
          </Paper>
        </Grid.Col>

        <Grid.Col span={{ base: 12, lg: 5 }}>
          <Paper p="md" style={{ minWidth: 0 }}>
            <Group justify="center" align="center" gap="md" wrap="wrap">
              <Stack gap="lg">{(["hat", "face", "neck"] as Slot[]).map(place)}</Stack>
              <Box>{you}</Box>
              <Stack gap="lg">
                {(["back", "body"] as Slot[]).map(place)}
                <UnstyledButton onClick={press({ in: "hand" })} {...drop({ in: "hand" })} {...(bag?.hand ? drag({ in: "hand" }) : {})} aria-label="In your hand">
                  <Paper withBorder p={6} w={124} style={{ borderStyle: "dashed", borderColor: samePlace(picked, { in: "hand" }) ? "var(--vox-amber)" : "rgba(255,181,71,0.5)" }}>
                    <Text fz={10} c="moon.5" tt="uppercase" fw={700}>
                      In hand
                    </Text>
                    <Text fz="xs" fw={bag?.hand ? 600 : 400} c={bag?.hand ? undefined : "moon.5"} truncate>
                      {bag?.hand?.name ?? (wearing.hand ? `${wearing.hand} (worn)` : "A tool from your bag")}
                    </Text>
                  </Paper>
                </UnstyledButton>
              </Stack>
            </Group>
            <Text fz={10} c="moon.5" tt="uppercase" fw={700} mt="md" mb={4} ta="center">
              Belt: quick use in the game
            </Text>
            <Group justify="center" gap="xs">
              {(bag?.belt ?? [null, null, null, null]).map((b, i) => (
                <UnstyledButton
                  key={i}
                  onClick={press({ in: "belt", at: i })}
                  {...drop({ in: "belt", at: i })}
                  {...(b ? drag({ in: "belt", at: i }) : {})}
                  aria-label={`Belt ${i + 1}: ${b ? b.name : "empty"}`}
                  aria-pressed={samePlace(picked, { in: "belt", at: i })}
                >
                  <Tile item={b} size={66} selected={samePlace(picked, { in: "belt", at: i })} label={`${i + 1}`} />
                </UnstyledButton>
              ))}
            </Group>
            {moveNote && (
              <Alert color="ember" mt="xs" role="alert">
                {moveNote}
              </Alert>
            )}
          </Paper>
        </Grid.Col>

        <Grid.Col span={{ base: 12, lg: 4 }}>
          <Paper p="md" style={{ minWidth: 0 }}>
            <Group justify="space-between" mb={4}>
              <Title order={3} fz="h5">
                Bag
              </Title>
              {bag && (
                <Text size="sm" fw={700} c="amber.4">
                  {bag.coins.toLocaleString()} copper
                </Text>
              )}
            </Group>
            {!bag ? (
              <Text size="sm" c="moon.5">
                Your bag is kept by the worlds, and they can't be asked right now. Try again later.
              </Text>
            ) : (
              <>
                <Group justify="space-between" mb={4}>
                  <Text size="xs" c="moon.5">
                    {bag.slots.filter(Boolean).length} of {bag.slots.length} slots
                  </Text>
                  <Text size="xs" c="moon.5">
                    worth {worth(bag).toLocaleString()} copper
                  </Text>
                </Group>
                <Progress value={(bag.slots.filter(Boolean).length / Math.max(1, bag.slots.length)) * 100} size="xs" mb="sm" />
                <SimpleGrid cols={{ base: 4, sm: 6 }} spacing={6}>
                  {bag.slots.map((b, i) => (
                    <UnstyledButton
                      key={i}
                      onClick={press({ in: "bag", at: i })}
                      {...drop({ in: "bag", at: i })}
                      {...(b ? drag({ in: "bag", at: i }) : {})}
                      aria-label={b ? `${b.name}, ${b.count}` : `Empty slot ${i + 1}`}
                      aria-pressed={samePlace(picked, { in: "bag", at: i })}
                    >
                      <Tile item={b} selected={samePlace(picked, { in: "bag", at: i })} />
                    </UnstyledButton>
                  ))}
                </SimpleGrid>
                {bag.loose.length > 0 && (
                  <Text size="xs" c="moon.5" mt="xs">
                    Not in a slot: {bag.loose.map((l) => `${l.name} (${l.count})`).join(", ")}.
                  </Text>
                )}
                <Paper withBorder p="sm" mt="md" mih={104}>
                  {sel && picked ? (
                    <Stack gap={6}>
                      <Group justify="space-between">
                        <Text fw={700}>{sel.name}</Text>
                        <Badge size="xs" variant="light" color="gray">
                          {sel.group}
                        </Badge>
                      </Group>
                      <Text size="xs" c="moon.5">
                        {sel.count} of {sel.stack} in the stack · worth {sel.value} copper each
                      </Text>
                      <Group gap={6}>
                        {picked.in !== "hand" && sel.group === "tool" && (
                          <Button size="compact-xs" onClick={() => go(picked, { in: "hand" })}>
                            Hold
                          </Button>
                        )}
                        {picked.in === "bag" && bag.belt.some((x) => !x) && (
                          <Button size="compact-xs" variant="light" onClick={() => go(picked, { in: "belt", at: bag.belt.findIndex((x) => !x) })}>
                            Put on belt
                          </Button>
                        )}
                        {picked.in !== "bag" && firstFree(bag) >= 0 && (
                          <Button size="compact-xs" variant="light" onClick={() => go(picked, { in: "bag", at: firstFree(bag) })}>
                            Back in the bag
                          </Button>
                        )}
                      </Group>
                    </Stack>
                  ) : (
                    <Text size="xs" c="moon.5">
                      Pick something to see it, or drag it to your hand or your belt. The world you play in checks what you carry; here you only arrange it, and not while you are in a world.
                    </Text>
                  )}
                </Paper>
                <Group justify="flex-end" mt="sm" gap="sm">
                  {saveNote && (
                    <Text size="sm" c={saveNote === "Saved." ? "moon.5" : "ember.3"} role={saveNote === "Saved." ? "status" : "alert"}>
                      {saveNote}
                    </Text>
                  )}
                  <Button onClick={() => void save()} loading={saving} disabled={!dirty || saving}>
                    Save arrangement
                  </Button>
                </Group>
              </>
            )}
          </Paper>
        </Grid.Col>
      </Grid>
    </Stack>
  );
}
