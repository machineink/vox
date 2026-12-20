// The prototype's Inventory tab (docs/design/wearable-outfits.md, section 6): a loadout screen in the
// manner of an extraction shooter's. Your holdings on the left (coins, deeds, keys, banners,
// trophies: today's vox.fail/inventory), you in the middle with what you wear in its six places
// round the body and what you hold, a belt of quick-use slots under you, and your bag on the right
// (the server's player_bag, in slots with stacks). Drag between the bag, the hand and the belt, or
// click a thing and use its buttons. Fake data; the real moves would be checked by the world server.

import { Badge, Box, Button, Group, Paper, Progress, SimpleGrid, Stack, Text, Title, UnstyledButton } from "@mantine/core";
import { useState, type DragEvent, type ReactNode } from "react";
import { BAG, HELD, PURSE, SLOTS, byId, type Being, type BagSlot, type Slot, type Worn } from "./data";
import { Figure } from "./Figure";

const KIND_NAME = { coin: "Coins", deed: "Deeds", key: "Portal keys", banner: "Banners", trophy: "Trophies", wear: "Wardrobe" } as const;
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

/** Where a thing in the bag can be: a bag slot, the hand, or a belt slot. */
type Place = { in: "bag"; at: number } | { in: "hand" } | { in: "belt"; at: number };

function ItemTile({ item, size = 64, selected, label }: { item: BagSlot | null; size?: number; selected?: boolean; label?: string }) {
  return (
    <Box
      w={size}
      h={size}
      p={4}
      style={{
        borderRadius: 8,
        border: selected ? "2px solid var(--vox-amber)" : "1px solid var(--vox-edge)",
        background: item ? `linear-gradient(160deg, ${GROUP_COLOUR[item.group] ?? "#666"}33, rgba(255,255,255,0.03))` : "rgba(255,255,255,0.015)",
        display: "flex",
        flexDirection: "column",
        justifyContent: "space-between",
        position: "relative",
      }}
    >
      {item ? (
        <>
          <Box w={10} h={10} style={{ borderRadius: 2, background: GROUP_COLOUR[item.group] ?? "#666" }} />
          <Text size="10px" lh={1.1} fw={600}>
            {item.name}
          </Text>
          {item.count > 1 && (
            <Text size="11px" fw={700} style={{ position: "absolute", top: 3, right: 6 }}>
              {item.count}
            </Text>
          )}
        </>
      ) : (
        label && (
          <Text size="10px" c="dimmed" ta="center" mt="auto" mb="auto">
            {label}
          </Text>
        )
      )}
    </Box>
  );
}

/** One of the six places round the body; clicking opens it in the Wardrobe tab. */
function WornSlot({ slot, worn, onOpen }: { slot: Slot; worn: Worn; onOpen: (s: Slot) => void }) {
  const w = byId(worn[slot]);
  const name = SLOTS.find((s) => s.slot === slot)!.name;
  return (
    <UnstyledButton onClick={() => onOpen(slot)} aria-label={`${name}: ${w?.name ?? "nothing"}`}>
      <Paper withBorder p={6} w={124} style={{ background: w ? "rgba(255,181,71,0.06)" : undefined }}>
        <Text size="10px" c="dimmed" tt="uppercase" fw={700}>
          {name}
        </Text>
        <Text size="xs" fw={w ? 600 : 400} c={w ? undefined : "dimmed"} truncate>
          {w?.name ?? "Nothing"}
        </Text>
      </Paper>
    </UnstyledButton>
  );
}

export function Loadout({ being, worn, onOpen }: { being: Being; worn: Worn; onOpen: (s: Slot) => void }) {
  // the bread starts on the belt, not in the bag
  const [bag, setBag] = useState<(BagSlot | null)[]>(() => BAG.map((x, i) => (i === 4 ? null : x)));
  const [hand, setHand] = useState<BagSlot | null>(null);
  const [belt, setBelt] = useState<(BagSlot | null)[]>([BAG[4] ?? null, null, null, null]);
  const [picked, setPicked] = useState<Place | null>(null);
  const [kind, setKind] = useState<string>("");
  const [note, setNote] = useState<string | null>(null);

  const get = (p: Place): BagSlot | null => (p.in === "bag" ? bag[p.at] ?? null : p.in === "hand" ? hand : belt[p.at] ?? null);
  const put = (p: Place, v: BagSlot | null) => {
    if (p.in === "bag") setBag((b) => b.map((x, i) => (i === p.at ? v : x)));
    else if (p.in === "hand") setHand(v);
    else setBelt((b) => b.map((x, i) => (i === p.at ? v : x)));
  };
  /** Swap two places, refusing what a place does not take: only tools in the hand. */
  function move(from: Place, to: Place) {
    const a = get(from);
    const b = get(to);
    if (!a) return;
    if (to.in === "hand" && a.group !== "tool") return setNote(`${a.name} is not a tool: put it on the belt instead.`);
    if (from.in === "hand" && b && b.group !== "tool") return setNote(`${b.name} is not a tool.`);
    put(from, b);
    put(to, a);
    setPicked(null);
    setNote(null);
  }
  const firstFree = () => bag.findIndex((x) => x === null);
  const drag = (p: Place) => ({ draggable: true, onDragStart: (e: DragEvent) => e.dataTransfer.setData("text/plain", JSON.stringify(p)) });
  const drop = (p: Place) => ({
    onDragOver: (e: DragEvent) => e.preventDefault(),
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      const from = JSON.parse(e.dataTransfer.getData("text/plain")) as Place;
      move(from, p);
    },
  });
  const click = (p: Place) => () => {
    if (picked && JSON.stringify(picked) !== JSON.stringify(p)) return picked && get(picked) ? move(picked, p) : setPicked(p);
    setPicked(get(p) ? (picked ? null : p) : null);
  };
  const same = (p: Place) => !!picked && JSON.stringify(picked) === JSON.stringify(p);
  const sel = picked ? get(picked) : null;
  const used = bag.filter(Boolean).length;
  const worth = [...bag, ...belt, hand].reduce((s, x) => s + (x ? x.count * x.value : 0), 0);
  const kinds = ["", ...new Set(HELD.map((h) => h.kind))];
  const shownWorn: Worn = hand ? { ...worn, hand: undefined } : worn;

  return (
    <Group align="stretch" gap="lg" wrap="nowrap">
      {/* ---- holdings: B */}
      <Paper p="md" w={250} miw={250}>
        <Title order={4} mb={4}>
          Holdings
        </Title>
        <Text size="xs" c="dimmed" mb="sm">
          Kept by your account, in every world.
        </Text>
        <Group gap={4} mb="sm">
          {kinds.map((k) => (
            <Badge key={k} variant={kind === k ? "filled" : "light"} color={kind === k ? "amber" : "gray"} style={{ cursor: "pointer" }} onClick={() => setKind(k)}>
              {k ? KIND_NAME[k as keyof typeof KIND_NAME] : "All"}
            </Badge>
          ))}
        </Group>
        <Stack gap={6}>
          {HELD.filter((h) => !kind || h.kind === kind).map((h) => (
            <Paper key={h.id} withBorder p={8}>
              <Text size="sm" fw={600} lh={1.2}>
                {h.name}
              </Text>
              <Group justify="space-between">
                <Text size="xs" c="dimmed">
                  {h.sub}
                </Text>
                <Text size="10px" c="dimmed" tt="uppercase">
                  {KIND_NAME[h.kind]}
                </Text>
              </Group>
            </Paper>
          ))}
        </Stack>
      </Paper>

      {/* ---- you, with what you wear round the body, the hand and the belt */}
      <Paper p="md" style={{ flex: 1, minWidth: 440 }}>
        <Group justify="space-between" mb="xs">
          <Title order={4}>{being.name}</Title>
          <Text size="xs" c="dimmed">
            Click a place to change it
          </Text>
        </Group>
        <Group justify="center" align="center" gap="md" wrap="nowrap">
          <Stack gap="lg">
            <WornSlot slot="hat" worn={worn} onOpen={onOpen} />
            <WornSlot slot="face" worn={worn} onOpen={onOpen} />
            <WornSlot slot="neck" worn={worn} onOpen={onOpen} />
          </Stack>
          <Box
            style={{
              borderRadius: 12,
              padding: "8px 4px",
              background: "radial-gradient(ellipse at 50% 85%, rgba(255,181,71,0.16), rgba(15,21,36,0.6) 60%)",
            }}
          >
            <Figure being={being} worn={shownWorn} size={190} tool={hand?.id} />
          </Box>
          <Stack gap="lg">
            <WornSlot slot="back" worn={worn} onOpen={onOpen} />
            <WornSlot slot="body" worn={worn} onOpen={onOpen} />
            <UnstyledButton onClick={click({ in: "hand" })} {...drop({ in: "hand" })} {...(hand ? drag({ in: "hand" }) : {})}>
              <Paper withBorder p={6} w={124} style={{ borderColor: same({ in: "hand" }) ? "var(--vox-amber)" : "rgba(255,181,71,0.5)", borderStyle: "dashed" }}>
                <Text size="10px" c="dimmed" tt="uppercase" fw={700}>
                  In hand
                </Text>
                <Text size="xs" fw={hand ? 600 : 400} c={hand ? undefined : "dimmed"} truncate>
                  {hand?.name ?? (byId(worn.hand)?.name ? `${byId(worn.hand)!.name} (worn)` : "A tool from your bag")}
                </Text>
              </Paper>
            </UnstyledButton>
          </Stack>
        </Group>
        <Text size="10px" c="dimmed" tt="uppercase" fw={700} mt="md" mb={4} ta="center">
          Belt: quick use in the game (keys 1 to 4)
        </Text>
        <Group justify="center" gap="xs">
          {belt.map((b, i) => (
            <UnstyledButton key={i} onClick={click({ in: "belt", at: i })} {...drop({ in: "belt", at: i })} {...(b ? drag({ in: "belt", at: i }) : {})}>
              <ItemTile item={b} size={70} selected={same({ in: "belt", at: i })} label={`${i + 1}`} />
            </UnstyledButton>
          ))}
        </Group>
        {note && (
          <Text size="xs" c="ember.3" ta="center" mt="xs" role="status">
            {note}
          </Text>
        )}
      </Paper>

      {/* ---- the bag: C */}
      <Paper p="md" w={420} miw={420}>
        <Group justify="space-between" mb={4}>
          <Title order={4}>Bag</Title>
          <Text size="sm" fw={700} c="amber.4">
            {PURSE.toLocaleString()} copper
          </Text>
        </Group>
        <Group justify="space-between" mb={4}>
          <Text size="xs" c="dimmed">
            {used} of {bag.length} slots
          </Text>
          <Text size="xs" c="dimmed">
            worth {worth.toLocaleString()} copper
          </Text>
        </Group>
        <Progress value={(used / bag.length) * 100} size="xs" mb="sm" />
        <SimpleGrid cols={6} spacing={6}>
          {bag.map((b, i) => (
            <UnstyledButton key={i} onClick={click({ in: "bag", at: i })} {...drop({ in: "bag", at: i })} {...(b ? drag({ in: "bag", at: i }) : {})}>
              <ItemTile item={b} size={60} selected={same({ in: "bag", at: i })} />
            </UnstyledButton>
          ))}
        </SimpleGrid>
        <Paper withBorder p="sm" mt="md" mih={112}>
          {sel && picked ? (
            <Detail item={sel}>
              {picked.in !== "hand" && sel.group === "tool" && (
                <Button size="compact-xs" onClick={() => move(picked, { in: "hand" })}>
                  Hold
                </Button>
              )}
              {picked.in === "bag" && belt.some((x) => !x) && (
                <Button size="compact-xs" variant="light" onClick={() => move(picked, { in: "belt", at: belt.findIndex((x) => !x) })}>
                  Put on belt
                </Button>
              )}
              {picked.in !== "bag" && firstFree() >= 0 && (
                <Button size="compact-xs" variant="light" onClick={() => move(picked, { in: "bag", at: firstFree() })}>
                  Back in the bag
                </Button>
              )}
              <Button size="compact-xs" variant="default" onClick={() => setPicked(null)}>
                Done
              </Button>
            </Detail>
          ) : (
            <Text size="xs" c="dimmed">
              Pick something to see it, or drag it to your hand or your belt. What you carry is saved with your account and checked by the world you are in; here you can only arrange it.
            </Text>
          )}
        </Paper>
      </Paper>
    </Group>
  );
}

function Detail({ item, children }: { item: BagSlot; children: ReactNode }) {
  return (
    <Stack gap={6}>
      <Group justify="space-between">
        <Text fw={700}>{item.name}</Text>
        <Badge size="xs" variant="light" color="gray">
          {item.group}
        </Badge>
      </Group>
      <Text size="xs" c="dimmed">
        {item.count} of {item.stack} in the stack · worth {item.value} copper each
      </Text>
      <Group gap={6}>{children}</Group>
    </Stack>
  );
}
