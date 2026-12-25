// The Character page's Inventory tab (docs/design/wearable-outfits.md, section 6): a loadout. On
// the left what the account holds (coins, deeds, portal keys, banners, trophies); in the middle you,
// with the six places you wear things laid round you, the hand and the belt; on the right the bag the
// worlds keep, in slots. Things are dragged (or picked, then placed) between the bag, the hand and
// the belt; Save arrangement sends it to the world's host, which checks it again (vox-server's
// bag.rs). `LoadoutView` has no calls in it (it renders to markup in a test); `Loadout` loads and saves.

import { Badge, Box, Button, Chip, Group, Paper, Progress, SimpleGrid, Stack, Text, Title, UnstyledButton } from "@mantine/core";
import { useCallback, useEffect, useState, type DragEvent, type ReactNode } from "react";
import { accountInventory, accountSetBag, type Bag, type BagItem, type Holding, type Slot } from "./api";
import { at, firstFree, layoutOf, move, sameLayout, samePlace, worth, type Place } from "./bag";
import { SLOTS } from "./cast";

const KIND_NAME: Record<string, string> = { coin: "Coins", deed: "Deeds", key: "Portal keys", banner: "Banners", trophy: "Trophies" };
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
      h={size}
      p={4}
      style={{
        borderRadius: 8,
        border: selected ? "2px solid var(--mantine-color-amber-6)" : "1px solid var(--vox-edge)",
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
          <Text fz={10} c="dimmed" ta="center" m="auto">
            {label}
          </Text>
        )
      )}
    </Box>
  );
}

interface ViewProps {
  holdings: Holding[];
  /** null: the worlds' host could not be asked */
  bag: Bag | null;
  /** worn item names by place, for the six places round you */
  wearing: Partial<Record<Slot, string>>;
  /** you, drawn (the turntable or a portrait) */
  you: ReactNode;
  dirty: boolean;
  saving: boolean;
  note: string | null;
  onBag: (bag: Bag) => void;
  onNote: (note: string | null) => void;
  onSave: () => void;
  /** a place round you was pressed: open it in the Wardrobe */
  onOpen: (slot: Slot) => void;
}

export function LoadoutView(p: ViewProps) {
  const [picked, setPicked] = useState<Place | null>(null);
  const [kind, setKind] = useState("");
  const kinds = ["", ...new Set(p.holdings.filter((h) => h.kind !== "wear").map((h) => h.kind))];
  const bag = p.bag;

  function go(from: Place, to: Place) {
    if (!bag) return;
    const r = move(bag, from, to);
    if ("refused" in r) p.onNote(r.refused);
    else {
      p.onBag(r.bag);
      p.onNote(null);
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
  const place = (slot: Slot) => {
    const name = SLOTS.find(([s]) => s === slot)?.[1] ?? slot;
    const w = p.wearing[slot];
    return (
      <UnstyledButton key={slot} onClick={() => p.onOpen(slot)} aria-label={`${name}: ${w ?? "nothing"}`}>
        <Paper withBorder p={6} w={124} style={{ background: w ? "rgba(255,181,71,0.06)" : undefined }}>
          <Text fz={10} c="dimmed" tt="uppercase" fw={700}>
            {name}
          </Text>
          <Text fz="xs" fw={w ? 600 : 400} c={w ? undefined : "dimmed"} truncate>
            {w ?? "Nothing"}
          </Text>
        </Paper>
      </UnstyledButton>
    );
  };

  return (
    <Group align="stretch" gap="lg" wrap="nowrap" p="xl">
      <Paper p="md" w={240} miw={240}>
        <Title order={3} fz="h5">
          Holdings
        </Title>
        <Text size="xs" c="dimmed" mb="sm">
          Kept by your account, in every world.
        </Text>
        <Group gap={4} mb="sm">
          {kinds.map((k) => (
            <Chip key={k} checked={kind === k} onChange={() => setKind(k)} size="xs">
              {k ? (KIND_NAME[k] ?? k) : "All"}
            </Chip>
          ))}
        </Group>
        <Stack gap={6}>
          {p.holdings
            .filter((h) => h.kind !== "wear" && (!kind || h.kind === kind))
            .map((h) => (
              <Paper key={h.id} withBorder p={8}>
                <Text size="sm" fw={600} lh={1.2}>
                  {h.name}
                </Text>
                <Group justify="space-between">
                  <Text size="xs" c="dimmed">
                    {h.kind === "coin" ? `${Number(h.amount ?? 0).toLocaleString()} ${h.code ?? ""}` : (h.world_name ?? "")}
                  </Text>
                  <Text fz={10} c="dimmed" tt="uppercase">
                    {KIND_NAME[h.kind] ?? h.kind}
                  </Text>
                </Group>
              </Paper>
            ))}
        </Stack>
      </Paper>

      <Paper p="md" style={{ flex: 1, minWidth: 420 }}>
        <Group justify="center" align="center" gap="md" wrap="nowrap">
          <Stack gap="lg">{(["hat", "face", "neck"] as Slot[]).map(place)}</Stack>
          <Box>{p.you}</Box>
          <Stack gap="lg">
            {(["back", "body"] as Slot[]).map(place)}
            <UnstyledButton onClick={press({ in: "hand" })} {...drop({ in: "hand" })} {...(bag?.hand ? drag({ in: "hand" }) : {})} aria-label="In your hand">
              <Paper withBorder p={6} w={124} style={{ borderStyle: "dashed", borderColor: samePlace(picked, { in: "hand" }) ? "var(--mantine-color-amber-6)" : "rgba(255,181,71,0.5)" }}>
                <Text fz={10} c="dimmed" tt="uppercase" fw={700}>
                  In hand
                </Text>
                <Text fz="xs" fw={bag?.hand ? 600 : 400} c={bag?.hand ? undefined : "dimmed"} truncate>
                  {bag?.hand?.name ?? (p.wearing.hand ? `${p.wearing.hand} (worn)` : "A tool from your bag")}
                </Text>
              </Paper>
            </UnstyledButton>
          </Stack>
        </Group>
        <Text fz={10} c="dimmed" tt="uppercase" fw={700} mt="md" mb={4} ta="center">
          Belt: quick use in the game
        </Text>
        <Group justify="center" gap="xs">
          {(bag?.belt ?? [null, null, null, null]).map((b, i) => (
            <UnstyledButton key={i} onClick={press({ in: "belt", at: i })} {...drop({ in: "belt", at: i })} {...(b ? drag({ in: "belt", at: i }) : {})} aria-label={b ? `Belt ${i + 1}: ${b.name}` : `Belt ${i + 1}: empty`}>
              <Tile item={b} size={66} selected={samePlace(picked, { in: "belt", at: i })} label={`${i + 1}`} />
            </UnstyledButton>
          ))}
        </Group>
        {p.note && (
          <Text size="xs" c="ember.3" ta="center" mt="xs" role={p.note === "Saved." ? "status" : "alert"}>
            {p.note}
          </Text>
        )}
      </Paper>

      <Paper p="md" w={420} miw={420}>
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
          <Text size="sm" c="dimmed">
            Your bag is kept by the worlds, and they can't be asked right now. Try again later.
          </Text>
        ) : (
          <>
            <Group justify="space-between" mb={4}>
              <Text size="xs" c="dimmed">
                {bag.slots.filter(Boolean).length} of {bag.slots.length} slots
              </Text>
              <Text size="xs" c="dimmed">
                worth {worth(bag).toLocaleString()} copper
              </Text>
            </Group>
            <Progress value={(bag.slots.filter(Boolean).length / Math.max(1, bag.slots.length)) * 100} size="xs" mb="sm" />
            <SimpleGrid cols={6} spacing={6}>
              {bag.slots.map((b, i) => (
                <UnstyledButton key={i} onClick={press({ in: "bag", at: i })} {...drop({ in: "bag", at: i })} {...(b ? drag({ in: "bag", at: i }) : {})} aria-label={b ? `${b.name}, ${b.count}` : `Empty slot ${i + 1}`} aria-pressed={samePlace(picked, { in: "bag", at: i })}>
                  <Tile item={b} selected={samePlace(picked, { in: "bag", at: i })} />
                </UnstyledButton>
              ))}
            </SimpleGrid>
            {bag.loose.length > 0 && (
              <Text size="xs" c="dimmed" mt="xs">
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
                  <Text size="xs" c="dimmed">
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
                <Text size="xs" c="dimmed">
                  Pick something to see it, or drag it to your hand or your belt. The world you play in checks what you carry; here you only arrange it, and not while you are in a world.
                </Text>
              )}
            </Paper>
            <Group justify="flex-end" mt="sm">
              <Button onClick={p.onSave} loading={p.saving} disabled={!p.dirty || p.saving}>
                Save arrangement
              </Button>
            </Group>
          </>
        )}
      </Paper>
    </Group>
  );
}

interface Props {
  active: boolean;
  wearing: Partial<Record<Slot, string>>;
  you: ReactNode;
  onOpen: (slot: Slot) => void;
  onError: (message: string | null) => void;
}

export function Loadout({ active, wearing, you, onOpen, onError }: Props) {
  const [holdings, setHoldings] = useState<Holding[]>([]);
  const [bag, setBag] = useState<Bag | null>(null);
  const [saved, setSaved] = useState<Bag | null>(null);
  const [saving, setSaving] = useState(false);
  const [note, setNote] = useState<string | null>(null);

  const load = useCallback(() => {
    accountInventory()
      .then((inv) => {
        setHoldings(inv.items);
        setBag(inv.bag);
        setSaved(inv.bag);
      })
      .catch((e: unknown) => onError(String(e)));
  }, [onError]);
  // read each time the tab is shown: a world may have changed the bag meanwhile
  useEffect(() => {
    if (active) load();
  }, [active, load]);

  async function save() {
    if (!bag) return;
    setSaving(true);
    setNote(null);
    try {
      const now = await accountSetBag(layoutOf(bag));
      setBag(now);
      setSaved(now);
      setNote("Saved.");
    } catch (e) {
      setNote(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <LoadoutView
      holdings={holdings}
      bag={bag}
      wearing={wearing}
      you={you}
      dirty={!!bag && !!saved && !sameLayout(bag, saved)}
      saving={saving}
      note={note}
      onBag={setBag}
      onNote={setNote}
      onSave={() => void save()}
      onOpen={onOpen}
    />
  );
}
