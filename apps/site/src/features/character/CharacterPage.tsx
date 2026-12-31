// Who are you in Vox: the Character page at /create, the launcher's Character page ported to the
// web. Tabs across the top: Who (who you are), Wardrobe (what you wear, in six places) and Inventory
// (the loadout, Loadout.tsx). Who and Wardrobe share a preview column: the turntable, the six places
// and saved looks. The tab is the URL hash (#who, #wardrobe, #inventory). Saving writes the account's
// character and stays on this page. There are no collections on the web: a worn item this page does
// not know stays on and goes back as it was.

import { Alert, Box, Button, Chip, CloseButton, Grid, Group, Image, Loader, Modal, Paper, SegmentedControl, SimpleGrid, Stack, Tabs, Text, Title, UnstyledButton } from "@mantine/core";
import { useMediaQuery } from "@mantine/hooks";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api, messageOf } from "../../api/client";
import { useApi, useLoad, useSignedIn } from "../../api/hooks";
import type { CastMember, Catalogue, Character, Feats, Inventory, People, Slot, Wallet, WardrobeItem } from "../../api/types";
import { Page } from "../../components/Page";
import { Problem } from "../../components/Problem";
import { Ledger, Standing } from "../inventory/InventoryPage";
import { FeatsPanel } from "../inventory/FeatsPanel";
import { ItemDetail } from "../inventory/ItemDetail";
import { Loadout, SLOTS } from "./Loadout";
import { Turntable } from "./Turntable";
import type { Worn } from "./preview";

export type Tab = "who" | "wardrobe" | "inventory";
const TABS: Tab[] = ["who", "wardrobe", "inventory"];

/** The tab the URL hash names (#who, #wardrobe, #inventory), or none. */
function hashTab(): Tab | null {
  const h = location.hash.slice(1);
  return TABS.find((t) => t === h) ?? null;
}

const GROUPS: [string, string][] = [
  ["Main", "Vox's own"],
  ["Folk", "Folk of the realms"],
  ["Cast", "The cast"],
  ["Animals", "Animals"],
];

/** What each place holds, in a few words (the Wardrobe tab). */
const SLOT_HINTS: Record<Slot, string> = {
  body: "Clothes on the body, arms and legs, cut to whoever wears them",
  hat: "Hats and helmets",
  face: "Glasses, masks, patches",
  neck: "Scarves, ties, collars",
  back: "Capes and packs",
  hand: "Something to hold",
};

type Wear = Partial<Record<Slot, string>>;

/** What is being edited: the character's model and one item (or none) per place. */
interface Pick {
  model: string;
  wear: Wear;
  /** Worn ids this page does not know. They stay worn and are sent back as they were. */
  kept?: string[];
}

/** A look saved under a name, kept on this computer. */
interface Look {
  name: string;
  pick: Pick;
}

const LOOKS_KEY = "vox.character.looks";

/** A pick as this page writes it: a model, one id per place, and the ids it kept. Anything else is not a pick. */
function isPick(v: unknown): v is Pick {
  if (!v || typeof v !== "object") return false;
  const p = v as Record<string, unknown>;
  if (typeof p.model !== "string" || !p.wear || typeof p.wear !== "object" || Array.isArray(p.wear)) return false;
  if (!Object.values(p.wear as Record<string, unknown>).every((id) => typeof id === "string")) return false;
  return p.kept === undefined || (Array.isArray(p.kept) && p.kept.every((id) => typeof id === "string"));
}

function isLook(v: unknown): v is Look {
  if (!v || typeof v !== "object") return false;
  const l = v as Record<string, unknown>;
  return typeof l.name === "string" && isPick(l.pick);
}

/** The looks kept on this computer. Storage can hold anything, so each look is checked before use. */
function readLooks(): Look[] {
  try {
    const v = JSON.parse(localStorage.getItem(LOOKS_KEY) ?? "[]") as unknown;
    return Array.isArray(v) ? v.filter(isLook).slice(0, 12) : [];
  } catch {
    return [];
  }
}

function writeLooks(looks: Look[]) {
  try {
    localStorage.setItem(LOOKS_KEY, JSON.stringify(looks.slice(0, 12)));
  } catch {
    // no storage: the looks last the session
  }
}

/** The ids worn, in place order, none for an empty place. */
function wearIds(wear: Wear): string[] {
  return SLOTS.flatMap(([s]) => (wear[s] ? [wear[s] as string] : []));
}

/** The body of `PUT /api/character`: what is picked, then what the page kept. */
function saveBody(pick: Pick): { model: string; wear: string[] } {
  return { model: pick.model, wear: [...wearIds(pick.wear), ...(pick.kept ?? [])] };
}

function samePick(a: Pick, b: Pick): boolean {
  return a.model === b.model && wearIds(a.wear).join() === wearIds(b.wear).join() && (a.kept ?? []).join() === (b.kept ?? []).join();
}

/** The wardrobe's label without its article: "a cowboy hat" is "cowboy hat". */
function itemName(item: WardrobeItem): string {
  return item.label.replace(/^(a|an|the|some) /, "");
}

/** What the account has as a pick, or the first character with nothing worn when it has none. */
function startingPick(cat: Catalogue, have: Character | null | undefined): Pick | null {
  if (have) {
    const wear: Wear = {};
    const kept: string[] = [];
    for (const id of have.wear) {
      const item = cat.wardrobe.find((w) => w.id === id);
      // a second thing in one place is kept, not dropped: saving sends back everything that was worn
      if (!item || wear[item.slot]) kept.push(id);
      else wear[item.slot] = id;
    }
    return kept.length > 0 ? { model: have.model, wear, kept } : { model: have.model, wear };
  }
  const first = cat.characters[0];
  return first ? { model: first.model, wear: {} } : null;
}

/** What is worn as the turntable takes it: one per place, in place order, with its files. */
function wornOf(pick: Pick, cat: Catalogue): Worn[] {
  return SLOTS.flatMap(([slot]) => {
    const item = cat.wardrobe.find((w) => w.id === pick.wear[slot]);
    return item ? [{ slot, id: item.id, file: item.file, ...(item.files ? { files: item.files } : {}) }] : [];
  });
}

/** Characters grouped by family, in catalogue order: a character without one is a family of one. */
type Family = [CastMember, ...CastMember[]];

function familiesOf(cs: CastMember[]): Family[] {
  const by = new Map<string, Family>();
  for (const c of cs) {
    const k = c.family ?? c.model;
    const f = by.get(k);
    if (f) f.push(c);
    else by.set(k, [c]);
  }
  return [...by.values()];
}

export function CharacterPage() {
  const me = useSignedIn();
  const cat = useApi<Catalogue>("/api/catalogue");
  const [pick, setPick] = useState<Pick>();
  const [saved, setSaved] = useState<Pick>();
  const [hasCharacter, setHasCharacter] = useState(false);
  const [tab, setTab] = useState<Tab | null>(hashTab);
  const [slot, setSlot] = useState<Slot>("body");
  const [looks, setLooks] = useState<Look[]>(readLooks);
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string>();

  // start from what you have, or the first character; the tab is the hash's, else where you are
  useEffect(() => {
    if (!cat.data || !me.data?.name || pick) return;
    const start = startingPick(cat.data, me.data.character);
    if (!start) return;
    setPick(start);
    setSaved(start);
    setHasCharacter(!!me.data.character);
    setTab((t) => t ?? (me.data?.character ? "wardrobe" : "who"));
  }, [cat.data, me.data, pick]);

  // back and forward between the tabs' hashes
  useEffect(() => {
    const onHash = () => {
      const t = hashTab();
      if (t) setTab(t);
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  const worn = useMemo(() => (cat.data && pick ? wornOf(pick, cat.data) : []), [cat.data, pick]);

  function changeTab(t: Tab) {
    setTab(t);
    history.replaceState(null, "", `#${t}`);
  }

  function edit(next: Pick) {
    setPick(next);
    setStatus(null);
  }

  async function save() {
    if (!pick) return;
    setSaving(true);
    setError(undefined);
    setStatus(null);
    try {
      await api("/api/character", "PUT", saveBody(pick));
      setSaved(pick);
      setHasCharacter(true);
      setStatus("Saved. Your next game uses it.");
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setSaving(false);
    }
  }

  if (cat.error || me.error) return <Page><Problem error={cat.error ?? me.error} /></Page>;
  if (!cat.data || !pick || !saved) return <Page><Loader /></Page>;

  const catalogue = cat.data;
  const shown: Tab = tab ?? "who";
  const who = catalogue.characters.find((c) => c.model === pick.model);
  const dirty = !samePick(pick, saved);
  const wearing: Partial<Record<Slot, string>> = {};
  for (const [s] of SLOTS) {
    const w = catalogue.wardrobe.find((x) => x.id === pick.wear[s]);
    if (w) wearing[s] = itemName(w);
  }

  return (
    <Page>
      <Tabs value={shown} onChange={(t) => t && changeTab(t as Tab)}>
        <Tabs.List>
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

      <Stack gap="sm" pt="lg">
        <Group justify="space-between" align="flex-end" wrap="wrap">
          <div>
            <Title order={2}>{hasCharacter ? "Your character" : "Make your character"}</Title>
            <Text c="moon.5" size="sm">
              Who you are and what you wear. Any outfit fits anyone: it is cut to their body. It goes with your account, so every game and the website show it.
            </Text>
          </div>
          <Group gap="sm" wrap="wrap">
            {status && (
              <Text c="moon.5" size="sm" role="status">
                {status}
              </Text>
            )}
            {dirty && hasCharacter && (
              <Button
                variant="default"
                onClick={() => {
                  setPick(saved);
                  setStatus("Put back as saved.");
                }}
              >
                Undo changes
              </Button>
            )}
            <Button onClick={() => void save()} loading={saving} disabled={hasCharacter && !dirty}>
              {hasCharacter ? "Save character" : "Create character"}
            </Button>
          </Group>
        </Group>
        {error && (
          <Alert color="ember" role="alert">
            {error}
          </Alert>
        )}
      </Stack>

      {shown === "inventory" ? (
        <InventoryTab
          wearing={wearing}
          you={<Turntable who={who} worn={worn} compact />}
          onOpen={(s) => {
            changeTab("wardrobe");
            setSlot(s);
          }}
        />
      ) : (
        <Grid gap="xl" pt="xl">
          <Grid.Col span={{ base: 12, md: 5, lg: 4 }}>
            <Preview
            catalogue={catalogue}
            pick={pick}
            onPick={edit}
            who={who}
            worn={worn}
            highlight={shown === "wardrobe" ? slot : undefined}
            onOpen={(s) => {
              changeTab("wardrobe");
              setSlot(s);
            }}
            looks={looks}
            onLooks={(l) => {
              setLooks(l);
              writeLooks(l);
            }}
          />
          </Grid.Col>
          <Grid.Col span={{ base: 12, md: 7, lg: 8 }}>
          <Paper p="lg">
            {shown === "who" ? (
              <Who catalogue={catalogue} pick={pick} onPick={edit} />
            ) : (
              <WardrobeGrid catalogue={catalogue} pick={pick} onPick={edit} slot={slot} onSlot={setSlot} />
            )}
          </Paper>
          </Grid.Col>
        </Grid>
      )}
    </Page>
  );
}

/** What the Inventory tab reads each time it opens. */
interface InventoryData {
  inv: Inventory;
  wallet: Wallet;
  feats: Feats;
  people: People;
}

/** The Inventory tab: your authority, the loadout, then the feats and the ledger, as the old Inventory page had them. */
function InventoryTab({ wearing, you, onOpen }: { wearing: Partial<Record<Slot, string>>; you: ReactNode; onOpen: (s: Slot) => void }) {
  const load = useLoad<InventoryData>(async () => {
    const [inv, wallet, feats, people] = await Promise.all([
      api<Inventory>("/api/inventory"),
      api<Wallet>("/api/wallet"),
      api<Feats>("/api/feats"),
      api<People>("/api/people"),
    ]);
    return { inv, wallet, feats, people };
  });
  // the holding whose page is open, by id: after a reload it shows what the holding is now
  const [picked, setPicked] = useState<string>();
  if (load.error) return <Box pt="xl"><Problem error={load.error} /></Box>;
  if (!load.data) return <Box pt="xl"><Loader /></Box>;
  const { inv, wallet, feats, people } = load.data;
  const item = inv.items.find((i) => i.id === picked);
  return (
    <Stack gap="xl" pt="xl">
      <Standing wallet={wallet} />
      <Loadout inv={inv} wearing={wearing} you={you} onOpen={onOpen} onPick={(i) => setPicked(i.id)} />
      <Modal opened={!!item} onClose={() => setPicked(undefined)} title={item?.name} size="lg">
        <ItemDetail item={item} groups={people.crews.filter((c) => c.kind === "group")} reload={load.reload} onGone={() => setPicked(undefined)} />
      </Modal>
      <SimpleGrid cols={{ base: 1, md: 2 }} spacing="lg">
        <Paper aria-labelledby="feats-h">
          <Title order={2} id="feats-h">
            Feats
          </Title>
          <Text c="moon.5" mb="md">
            What authority is for. Feats happen where you last stood in a world, so go there first.
          </Text>
          <FeatsPanel feats={feats} reload={load.reload} />
        </Paper>
        <Paper aria-labelledby="ledger-h">
          <Title order={2} id="ledger-h">
            Ledger
          </Title>
          <Text c="moon.5" mb="md">
            Every coin and every point of authority you've earned, spent, sent or been sent.
          </Text>
          <Ledger wallet={wallet} />
        </Paper>
      </SimpleGrid>
    </Stack>
  );
}

interface PreviewProps {
  catalogue: Catalogue;
  pick: Pick;
  onPick: (pick: Pick) => void;
  who: CastMember | undefined;
  worn: Worn[];
  /** the place the Wardrobe is showing, if the Wardrobe is the tab */
  highlight: Slot | undefined;
  onOpen: (slot: Slot) => void;
  looks: Look[];
  onLooks: (looks: Look[]) => void;
}

/** The column both Who and Wardrobe share: you turning, the six places, and saved looks. */
function Preview({ catalogue, pick, onPick, who, worn, highlight, onOpen, looks, onLooks }: PreviewProps) {
  const kept = pick.kept ?? [];
  // it sticks beside the list only when it sits beside it; on a phone it scrolls with the page
  const beside = useMediaQuery("(min-width: 62em)");
  return (
    <Paper p="lg" w="100%" maw={340} style={beside ? { position: "sticky", top: 16 } : undefined}>
      <Stack gap="sm">
        <Turntable who={who} worn={worn} />
        <Stack gap={2} role="list" aria-label="What you wear">
          {SLOTS.map(([s, label]) => {
            const id = pick.wear[s];
            const w = catalogue.wardrobe.find((x) => x.id === id);
            return (
              <Group
                key={s}
                role="listitem"
                justify="space-between"
                wrap="nowrap"
                px="xs"
                py={4}
                style={{ borderRadius: 8, background: s === highlight ? "rgba(255,181,71,0.10)" : undefined }}
              >
                <UnstyledButton style={{ flex: 1 }} onClick={() => onOpen(s)}>
                  <Group gap="xs" wrap="nowrap">
                    <Text size="xs" c="moon.5" w={52}>
                      {label}
                    </Text>
                    <Text size="sm" fw={w ? 600 : 400} c={w ? undefined : "moon.5"} truncate>
                      {w ? itemName(w) : "Nothing"}
                    </Text>
                  </Group>
                </UnstyledButton>
                {id && (
                  <CloseButton
                    size="sm"
                    aria-label={`Take off ${w ? itemName(w) : id}`}
                    onClick={() => onPick({ ...pick, wear: { ...pick.wear, [s]: undefined } })}
                  />
                )}
              </Group>
            );
          })}
        </Stack>
        {(kept.length > 0 || !who) && (
          <Text c="moon.5" size="sm">
            You also wear things from collections. This page keeps them. Change them in the Vox launcher, in Wardrobe. Players on the web see the built-in things only.
          </Text>
        )}
        <Looks looks={looks} onLooks={onLooks} pick={pick} onPick={onPick} />
      </Stack>
    </Paper>
  );
}

function Looks({ looks, onLooks, pick, onPick }: { looks: Look[]; onLooks: (l: Look[]) => void; pick: Pick; onPick: (p: Pick) => void }) {
  return (
    <Box>
      <Group justify="space-between" mb={4}>
        <Text size="xs" c="moon.5" tt="uppercase" fw={700}>
          Saved looks
        </Text>
        <Button size="compact-xs" variant="subtle" onClick={() => onLooks([...looks, { name: `Look ${looks.length + 1}`, pick }])} disabled={looks.length >= 12}>
          Save this look
        </Button>
      </Group>
      {looks.length === 0 ? (
        <Text size="xs" c="moon.5">
          Keep a look here to put it back on in one go. Looks stay on this computer.
        </Text>
      ) : (
        <Group gap={6}>
          {looks.map((l, i) => (
            <Chip key={i} size="xs" checked={samePick(l.pick, pick)} onChange={() => onPick(l.pick)}>
              {l.name}
            </Chip>
          ))}
          <Button size="compact-xs" variant="subtle" color="gray" onClick={() => onLooks([])}>
            Forget them
          </Button>
        </Group>
      )}
    </Box>
  );
}

function Who({ catalogue, pick, onPick }: { catalogue: Catalogue; pick: Pick; onPick: (p: Pick) => void }) {
  const [group, setGroup] = useState("all");
  const families = familiesOf(catalogue.characters);
  const open = families.find((f) => f.some((c) => c.model === pick.model));
  const who = catalogue.characters.find((c) => c.model === pick.model);
  return (
    <Stack>
      <SegmentedControl
        size="xs"
        value={group}
        onChange={setGroup}
        data={[{ value: "all", label: "Everyone" }, ...GROUPS.map(([value, label]) => ({ value, label }))]}
        style={{ alignSelf: "flex-start" }}
      />
      {GROUPS.filter(([g]) => group === "all" || g === group).map(([g, label]) => {
        const groupFamilies = familiesOf(catalogue.characters.filter((c) => c.group === g));
        if (!groupFamilies.length) return null;
        return (
          <Stack key={g} gap="xs">
            <Title order={3} fz="md">
              {label}
            </Title>
            <SimpleGrid cols={{ base: 3, sm: 4, lg: 6 }} spacing="xs" role="group" aria-label={label}>
              {groupFamilies.map((f) => {
                const picked = f.some((c) => c.model === pick.model);
                return (
                  <CastButton
                    key={f[0].model}
                    family={f}
                    picked={picked}
                    shown={(picked && who) || f[0]}
                    onPick={() => !picked && onPick({ ...pick, model: f[0].model })}
                  />
                );
              })}
            </SimpleGrid>
          </Stack>
        );
      })}
      {open && open.length > 1 && (
        <Stack gap={4}>
          <Text fz="sm" fw={700} id="variant-label">
            {open[0].family_name ?? open[0].name}: {open[0].family === "cat" ? "coat" : "look"}
          </Text>
          <Chip.Group multiple={false} value={pick.model} onChange={(v) => v && onPick({ ...pick, model: v })}>
            <Group gap={6} role="group" aria-labelledby="variant-label">
              {open.map((c) => (
                <Chip key={c.model} value={c.model} size="sm">
                  {c.coat ?? c.outfit ?? c.name}
                </Chip>
              ))}
            </Group>
          </Chip.Group>
        </Stack>
      )}
    </Stack>
  );
}

function WardrobeGrid({ catalogue, pick, onPick, slot, onSlot }: { catalogue: Catalogue; pick: Pick; onPick: (p: Pick) => void; slot: Slot; onSlot: (s: Slot) => void }) {
  const items = catalogue.wardrobe.filter((w) => w.slot === slot);
  const current = catalogue.wardrobe.find((w) => w.id === pick.wear[slot]);
  const wear = (id: string | undefined) => onPick({ ...pick, wear: { ...pick.wear, [slot]: id } });
  // the set's pieces that the catalogue has: an id it does not know is left out, not shown
  const setPieces = (current?.set ?? []).flatMap((id) => {
    const piece = catalogue.wardrobe.find((w) => w.id === id);
    return piece ? [piece] : [];
  });
  return (
    <Stack>
      <Group gap={6}>
        {SLOTS.map(([s, label]) => (
          <Chip key={s} checked={slot === s} onChange={() => onSlot(s)} size="sm">
            {label} · {catalogue.wardrobe.filter((w) => w.slot === s).length}
          </Chip>
        ))}
      </Group>
      <Text size="xs" c="moon.5">
        {SLOT_HINTS[slot]}.
      </Text>
      {current && setPieces.length > 0 && (
        <Alert variant="light" color="amber" p="xs">
          <Group justify="space-between" wrap="wrap">
            <Text size="sm">
              {itemName(current)} comes with {setPieces.map((piece) => itemName(piece)).join(" and ")}.
            </Text>
            <Button
              size="compact-sm"
              onClick={() => {
                const next = { ...pick.wear };
                for (const piece of setPieces) next[piece.slot] = piece.id;
                onPick({ ...pick, wear: next });
              }}
            >
              Wear the set
            </Button>
          </Group>
        </Alert>
      )}
      <SimpleGrid cols={{ base: 3, md: 4, xl: 5 }} spacing="xs" role="group" aria-label={`${SLOTS.find(([s]) => s === slot)?.[1] ?? slot}: what to wear`}>
        <WearButton name="Nothing" on={!current} onPress={() => wear(undefined)} />
        {items.map((w) => (
          <WearButton key={w.id} name={itemName(w)} on={pick.wear[slot] === w.id} onPress={() => wear(pick.wear[slot] === w.id ? undefined : w.id)} />
        ))}
      </SimpleGrid>
      {items.length === 0 && <Text size="sm">Nothing to wear here yet.</Text>}
    </Stack>
  );
}

function WearButton({ name, on, onPress }: { name: string; on: boolean; onPress: () => void }) {
  return (
    <UnstyledButton onClick={onPress} aria-pressed={on}>
      <Paper p="sm" withBorder h="100%" style={{ borderColor: on ? "var(--vox-amber)" : undefined, background: on ? "rgba(255,181,71,0.06)" : undefined }}>
        <Text size="sm" fw={600} lineClamp={2}>
          {name}
        </Text>
      </Paper>
    </UnstyledButton>
  );
}

function CastButton({ family, shown, picked, onPick }: { family: Family; shown: CastMember; picked: boolean; onPick: () => void }) {
  const name = family[0].family_name ?? family[0].name;
  const more = family.length > 1 ? `${family.length} ${family[0].family === "cat" ? "coats" : "looks"}` : undefined;
  return (
    <UnstyledButton
      onClick={onPick}
      aria-pressed={picked}
      aria-label={more ? `${name}, ${more}` : name}
      title={shown.about || shown.name}
      p={6}
      style={{
        borderRadius: 10,
        border: `2px solid ${picked ? "var(--vox-amber)" : "var(--vox-veil)"}`,
        background: picked ? "rgba(255,181,71,0.12)" : "rgba(255,255,255,0.04)",
        textAlign: "center",
      }}
    >
      <Image src={`/assets/${shown.portrait}`} alt="" loading="lazy" radius="sm" />
      <Text fz="xs" fw={700} mt={4} lineClamp={1}>
        {name}
      </Text>
      {more && (
        <Text fz={10} c="moon.5" lineClamp={1}>
          {more}
        </Text>
      )}
    </UnstyledButton>
  );
}
