// The Character page (docs/design/wearable-outfits.md, section 5): tabs across the top as on the Vox
// page. Who is who you are (families once, the cats by coat); Wardrobe is what you wear in six
// places, the game's own and your collections', any outfit cut to whoever wears it; both share the
// preview column (the turntable, the six places, saved looks). Inventory is the loadout
// (Loadout.tsx). Saving writes the account's character (the same one vox.fail/create sets), so the
// next PLAY uses it; a switch also sets Stream's model. `CharacterEditor` has no calls in it (it
// renders to markup in a test); `Character` loads and saves. The Wardrobe tab that was apart is here.

import {
  Alert,
  Badge,
  Box,
  Button,
  Checkbox,
  Chip,
  CloseButton,
  Group,
  Image,
  Loader,
  Paper,
  SegmentedControl,
  SimpleGrid,
  Stack,
  Tabs,
  Text,
  Title,
  UnstyledButton,
} from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  accountCatalogue,
  accountProfile,
  accountSetCharacter,
  getStreamSettings,
  listLookParts,
  saveStreamSettings,
  type CastMember,
  type Catalogue,
  type LookParts,
  type Slot,
} from "./api";
import { GROUPS, SLOTS, SLOT_HINTS, familiesOf, familyOf, itemName, samePick, saveBody, startingPick, type Family, type Pick } from "./cast";
import { packId, visibilityNote } from "./dress";
import { Loadout } from "./Loadout";
import { loadPortrait } from "./portraits";
import { Turntable } from "./preview/Turntable";
import type { Worn } from "./preview/placement";

export type Tab = "who" | "wardrobe" | "inventory";

/**
 * Whether the Inventory tab is shown. Off in launcher 0.3.6: vox.fail's directory does not yet take
 * the launcher's device credential on `/api/inventory` (it answers 401, and a 401 signs the launcher
 * out). Turn it on once a server release with `who_allowed` on those routes is live.
 */
export const INVENTORY_TAB = false;

/** One thing that can be worn: the game's own, or a collection's (`from` its name). */
export interface Wearable {
  id: string;
  name: string;
  slot: Slot;
  from: string | null;
  /** the game's own: its model and per-shape files, for the preview */
  file?: string;
  files?: Partial<Record<"standard" | "wide" | "peanut", string>>;
  set?: string[];
}

/** Everything that can be worn, the game's own first, then the installed collections'. */
export function wearablesOf(catalogue: Catalogue, parts: readonly LookParts[]): Wearable[] {
  return [
    ...catalogue.wardrobe.map((w) => ({ id: w.id, name: itemName(w), slot: w.slot, from: null, file: w.file, files: w.files, set: w.set })),
    ...parts.flatMap((p) =>
      p.items
        .filter((i) => SLOTS.some(([s]) => s === i.slot))
        .map((i) => ({ id: packId(p.id, i.id, p.hash), name: i.label.replace(/^(a|an|the|some) /, ""), slot: i.slot as Slot, from: p.name })),
    ),
  ];
}

/** A look saved under a name, kept on this machine. */
export interface Look {
  name: string;
  pick: Pick;
}

const LOOKS_KEY = "vox.character.looks";

/** A saved look in the shape this page writes. Anything else in storage (an old or edited file) is dropped. */
function validLook(v: unknown): v is Look {
  if (!v || typeof v !== "object") return false;
  const { name, pick } = v as { name?: unknown; pick?: unknown };
  if (typeof name !== "string" || !pick || typeof pick !== "object") return false;
  const { model, wear, kept } = pick as { model?: unknown; wear?: unknown; kept?: unknown };
  if (typeof model !== "string" || !wear || typeof wear !== "object") return false;
  if (!Object.values(wear).every((x) => x === undefined || typeof x === "string")) return false;
  return kept === undefined || (Array.isArray(kept) && kept.every((k) => typeof k === "string"));
}

export function readLooks(): Look[] {
  try {
    const v = JSON.parse(localStorage.getItem(LOOKS_KEY) ?? "[]") as unknown;
    return Array.isArray(v) ? v.filter(validLook).slice(0, 12) : [];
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

interface EditorProps {
  catalogue: Catalogue;
  parts: LookParts[];
  pick: Pick;
  onPick: (pick: Pick) => void;
  tab: Tab;
  onTab: (tab: Tab) => void;
  slot: Slot;
  onSlot: (slot: Slot) => void;
  /** The account already has a character: Save needs a change. */
  hasCharacter: boolean;
  dirty: boolean;
  saving: boolean;
  status: string | null;
  alsoStream: boolean;
  onAlsoStream: (on: boolean) => void;
  looks: Look[];
  onLooks: (looks: Look[]) => void;
  onSave: () => void;
  onUndo: () => void;
  /** show the Inventory tab (defaults to INVENTORY_TAB; tests set it) */
  showInventory?: boolean;
  /** the Inventory tab's content (Loadout); a test passes none */
  inventory?: React.ReactNode;
}

export function CharacterEditor(p: EditorProps) {
  const { catalogue, pick, tab } = p;
  const who = catalogue.characters.find((c) => c.model === pick.model);
  return (
    <>
      <Tabs value={tab} onChange={(t) => t && p.onTab(t as Tab)}>
        <Tabs.List px="xl" pt="xs">
          <Tabs.Tab value="who" fz="sm" fw={700} tt="uppercase">
            Who
          </Tabs.Tab>
          <Tabs.Tab value="wardrobe" fz="sm" fw={700} tt="uppercase">
            Wardrobe
          </Tabs.Tab>
          {(p.showInventory ?? INVENTORY_TAB) && (
            <Tabs.Tab value="inventory" fz="sm" fw={700} tt="uppercase">
              Inventory
            </Tabs.Tab>
          )}
        </Tabs.List>
      </Tabs>
      <Stack gap="lg" px="xl" pt="lg">
        <Group justify="space-between" align="flex-end" wrap="nowrap">
          <div>
            <Title order={2}>{p.hasCharacter ? "Your character" : "Make your character"}</Title>
            <Text c="dimmed" size="sm">
              Who you are and what you wear. Any outfit fits anyone: it is cut to their body. It goes with your account, so
              every game and the website show it.
            </Text>
          </div>
          <Group gap="sm" wrap="nowrap" style={{ flex: "none" }}>
            {p.status && (
              <Text c="dimmed" size="sm" role="status">
                {p.status}
              </Text>
            )}
            {p.dirty && p.hasCharacter && (
              <Button variant="default" onClick={p.onUndo}>
                Undo changes
              </Button>
            )}
            <Button onClick={p.onSave} loading={p.saving} disabled={p.hasCharacter && !p.dirty}>
              {p.hasCharacter ? "Save character" : "Create character"}
            </Button>
          </Group>
        </Group>
      </Stack>
      {tab === "inventory" && (p.showInventory ?? INVENTORY_TAB) ? (
        (p.inventory ?? null)
      ) : (
        <Group align="flex-start" gap="xl" wrap="nowrap" p="xl">
          <Preview {...p} who={who} />
          <Paper p="lg" style={{ flex: 1, minWidth: 0 }}>
            {tab === "who" ? <Who {...p} /> : <WardrobeGrid {...p} />}
          </Paper>
        </Group>
      )}
    </>
  );
}

function familyName(catalogue: Catalogue, parts: readonly LookParts[], model: string, who: CastMember | undefined): string {
  // a collection's character is named as its pack labels it, not by its id
  const packChar = parts.flatMap((p) => p.characters.map((c) => ({ id: packId(p.id, c.id, p.hash), label: c.label }))).find((c) => c.id === model);
  if (packChar) return packChar.label;
  const family = familyOf(catalogue, model);
  return who?.name ?? family?.[0].family_name ?? model;
}

/** What is worn as the turntable takes it: one per place, in place order, with its files. */
export function wornOf(pick: Pick, catalogue: Catalogue): Worn[] {
  return SLOTS.flatMap(([slot]) => {
    const item = catalogue.wardrobe.find((w) => w.id === pick.wear[slot]);
    return item ? [{ slot, id: item.id, file: item.file, ...(item.files ? { files: item.files } : {}) }] : [];
  });
}

function Preview(p: EditorProps & { who: CastMember | undefined }) {
  const { catalogue, pick, who } = p;
  const all = wearablesOf(catalogue, p.parts);
  const note = visibilityNote([...Object.values(pick.wear).filter((x): x is string => !!x), ...(pick.kept ?? [])], pick.model);
  return (
    <Paper p="lg" w={340} miw={340} style={{ position: "sticky", top: 16 }}>
      <Stack gap="sm">
        <div>
          <Text fw={700} ff="heading" fz="lg">
            {familyName(catalogue, p.parts, pick.model, who)}
          </Text>
        </div>
        <Box style={{ display: "flex", justifyContent: "center", borderRadius: 12, background: "radial-gradient(ellipse at 50% 85%, rgba(255,181,71,0.16), rgba(15,21,36,0.6) 60%)" }}>
          {who && <Turntable model={who.model} worn={wornOf(pick, catalogue)} size={{ w: 280, h: 320 }} fallback={<Portrait member={who} size={200} />} />}
        </Box>
        <Stack gap={2} role="list" aria-label="What you wear">
          {SLOTS.map(([slot, name]) => {
            const id = pick.wear[slot];
            const w = all.find((x) => x.id === id);
            return (
              <Group
                key={slot}
                role="listitem"
                justify="space-between"
                wrap="nowrap"
                px="xs"
                py={4}
                style={{ borderRadius: 8, background: slot === p.slot && p.tab === "wardrobe" ? "rgba(255,181,71,0.10)" : undefined }}
              >
                <UnstyledButton style={{ flex: 1 }} onClick={() => (p.onTab("wardrobe"), p.onSlot(slot))}>
                  <Group gap="xs" wrap="nowrap">
                    <Text size="xs" c="dimmed" w={52}>
                      {name}
                    </Text>
                    <Text size="sm" fw={w ? 600 : 400} c={w ? undefined : "dimmed"} truncate>
                      {w ? w.name : "Nothing"}
                    </Text>
                  </Group>
                </UnstyledButton>
                {id && <CloseButton size="sm" aria-label={`Take off ${w?.name ?? id}`} onClick={() => p.onPick({ ...pick, wear: { ...pick.wear, [slot]: undefined } })} />}
              </Group>
            );
          })}
        </Stack>
        {(pick.kept?.length ?? 0) > 0 && (
          <Text size="xs" c="dimmed">
            You also wear {pick.kept!.length} thing{pick.kept!.length === 1 ? "" : "s"} from a collection that is not installed here. They stay on.
          </Text>
        )}
        {note && (
          <Text size="xs" c="dimmed">
            {note}
          </Text>
        )}
        <Looks {...p} />
        <Checkbox
          checked={p.alsoStream}
          onChange={(e) => p.onAlsoStream(e.currentTarget.checked)}
          label="Also use this character in Stream"
          description="Sets the stream app's character when you save."
        />
      </Stack>
    </Paper>
  );
}

function Looks({ looks, onLooks, pick, onPick }: EditorProps) {
  return (
    <Box>
      <Group justify="space-between" mb={4}>
        <Text size="xs" c="dimmed" tt="uppercase" fw={700}>
          Saved looks
        </Text>
        <Button size="compact-xs" variant="subtle" onClick={() => onLooks([...looks, { name: `Look ${looks.length + 1}`, pick }])} disabled={looks.length >= 12}>
          Save this look
        </Button>
      </Group>
      {looks.length === 0 ? (
        <Text size="xs" c="dimmed">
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

function Who({ catalogue, parts, pick, onPick }: EditorProps) {
  const [group, setGroup] = useState("all");
  const open = familyOf(catalogue, pick.model);
  const packChars = parts.flatMap((p) => p.characters.map((c) => ({ model: packId(p.id, c.id, p.hash), label: c.label, from: p.name })));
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
        const families = familiesOf(catalogue.characters.filter((c) => c.group === g));
        if (!families.length) return null;
        return (
          <Stack key={g} gap="xs">
            <Title order={3} fz="md">
              {label}
            </Title>
            <SimpleGrid cols={{ base: 3, sm: 4, lg: 6 }} spacing="xs" role="group" aria-label={label}>
              {families.map((f) => (
                <CastButton
                  key={f[0].model}
                  family={f}
                  picked={f === open}
                  shown={(f === open && catalogue.characters.find((c) => c.model === pick.model)) || f[0]}
                  onPick={() => f !== open && onPick({ ...pick, model: f[0].model })}
                />
              ))}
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
      {packChars.length > 0 && (
        <Stack gap="xs">
          <Title order={3} fz="md">
            From your collections
          </Title>
          <Chip.Group multiple={false} value={pick.model} onChange={(v) => v && onPick({ ...pick, model: v })}>
            <Group gap={6}>
              {packChars.map((c) => (
                <Chip key={c.model} value={c.model} size="sm">
                  {c.label} ({c.from})
                </Chip>
              ))}
            </Group>
          </Chip.Group>
        </Stack>
      )}
    </Stack>
  );
}

function WardrobeGrid({ catalogue, parts, pick, onPick, slot, onSlot }: EditorProps) {
  const [from, setFrom] = useState("any");
  const all = wearablesOf(catalogue, parts);
  const sources = ["any", "Vox", ...new Set(all.flatMap((w) => (w.from ? [w.from] : [])))];
  const items = all.filter((w) => w.slot === slot && (from === "any" || (from === "Vox" ? w.from === null : w.from === from)));
  const current = all.find((w) => w.id === pick.wear[slot]);
  const emotes = parts.flatMap((p) => p.emotes.map((e) => `${e.label} (${p.name})`));
  const wear = (id: string | undefined) => onPick({ ...pick, wear: { ...pick.wear, [slot]: id } });
  return (
    <Stack>
      <Group gap={6}>
        {SLOTS.map(([s, name]) => (
          <Chip key={s} checked={slot === s} onChange={() => onSlot(s)} size="sm">
            {name} · {all.filter((w) => w.slot === s).length}
          </Chip>
        ))}
      </Group>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {SLOT_HINTS[slot]}.
        </Text>
        {sources.length > 2 && (
          <SegmentedControl size="xs" value={from} onChange={setFrom} data={sources.map((s) => ({ value: s, label: s === "any" ? "From anywhere" : s }))} />
        )}
      </Group>
      {current?.set && current.set.length > 0 && (
        <Alert variant="light" color="amber" p="xs">
          <Group justify="space-between" wrap="nowrap">
            <Text size="sm">
              {current.name} comes with {current.set.map((id) => all.find((w) => w.id === id)?.name ?? id).join(" and ")}.
            </Text>
            <Button
              size="compact-sm"
              onClick={() => {
                const next = { ...pick.wear };
                for (const id of current.set ?? []) {
                  const piece = all.find((w) => w.id === id);
                  if (piece) next[piece.slot] = id;
                }
                onPick({ ...pick, wear: next });
              }}
            >
              Wear the set
            </Button>
          </Group>
        </Alert>
      )}
      <SimpleGrid cols={{ base: 3, md: 4, xl: 5 }} spacing="xs" role="group" aria-label={`${SLOTS.find(([s]) => s === slot)?.[1]}: what to wear`}>
        <WearButton name="Nothing" on={!current} onPress={() => wear(undefined)} />
        {items.map((w) => (
          <WearButton key={w.id} name={w.name} from={w.from} on={pick.wear[slot] === w.id} onPress={() => wear(pick.wear[slot] === w.id ? undefined : w.id)} />
        ))}
      </SimpleGrid>
      {items.length === 0 && <Text size="sm">Nothing to wear here yet. Collections add more: see Vox · Installations.</Text>}
      {emotes.length > 0 && (
        <Text size="xs" c="dimmed">
          Emotes from your collections: {emotes.join(", ")}. Find them on the emote wheel in the game.
        </Text>
      )}
    </Stack>
  );
}

function WearButton({ name, from, on, onPress }: { name: string; from?: string | null; on: boolean; onPress: () => void }) {
  return (
    <UnstyledButton onClick={onPress} aria-pressed={on}>
      <Paper p="sm" withBorder h="100%" style={{ borderColor: on ? "var(--mantine-color-amber-6)" : undefined, background: on ? "rgba(255,181,71,0.06)" : undefined }}>
        <Text size="sm" fw={600} lineClamp={2}>
          {name}
        </Text>
        <Badge size="xs" variant="light" color={from ? "teal" : "gray"} mt={4}>
          {from ?? "Vox"}
        </Badge>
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
        border: `2px solid ${picked ? "var(--mantine-color-amber-6)" : "var(--mantine-color-dark-4)"}`,
        background: picked ? "var(--mantine-color-dark-5)" : "var(--mantine-color-dark-6)",
        textAlign: "center",
      }}
    >
      <Portrait member={shown} size={72} />
      <Text fz="xs" fw={700} mt={4} lineClamp={1}>
        {name}
      </Text>
      {more && (
        <Text fz={10} c="dimmed" lineClamp={1}>
          {more}
        </Text>
      )}
    </UnstyledButton>
  );
}

/** A portrait, fetched through Rust; a plain square with the name's first letter until it is there, or if it fails. */
function Portrait({ member, size }: { member: CastMember; size: number }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setSrc(null);
    loadPortrait(member.portrait)
      .then((s) => live && setSrc(s))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [member.portrait]);
  return src ? (
    <Image src={src} alt="" w={size} h={size} radius="sm" style={{ margin: "0 auto" }} />
  ) : (
    <Box w={size} h={size} style={{ margin: "0 auto", borderRadius: 6, background: "var(--mantine-color-dark-5)", display: "grid", placeItems: "center" }} aria-hidden>
      <Text c="dimmed" fw={700}>
        {member.name.slice(0, 1)}
      </Text>
    </Box>
  );
}

interface Props {
  signedIn: boolean;
  locked: boolean;
  onSignIn: () => void;
  /** Whether the page is the one shown: the account's character is read again then. */
  active: boolean;
  onError: (message: string | null) => void;
}

export function Character({ signedIn, locked, onSignIn, active, onError }: Props) {
  const [catalogue, setCatalogue] = useState<Catalogue | null>(null);
  const [parts, setParts] = useState<LookParts[]>([]);
  const [saved, setSaved] = useState<Pick | null>(null);
  const [hasCharacter, setHasCharacter] = useState(false);
  const [pick, setPick] = useState<Pick | null>(null);
  const [tab, setTab] = useState<Tab>("wardrobe");
  const [slot, setSlot] = useState<Slot>("body");
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [alsoStream, setAlsoStream] = useState(false);
  const [looks, setLooks] = useState<Look[]>(() => readLooks());
  // Edits in progress are kept when the page is shown again; only a first load or a sign-in reads.
  const [loaded, setLoaded] = useState(false);

  const load = useCallback(() => {
    Promise.all([accountCatalogue(), accountProfile(), listLookParts().catch(() => [] as LookParts[])])
      .then(([cat, profile, installed]) => {
        // a collection's items are known too: they are not "kept" when installed here
        const known = { ...cat, wardrobe: [...cat.wardrobe, ...wearablesOf({ characters: [], wardrobe: [] }, installed).map((w) => ({ id: w.id, slot: w.slot, label: w.name, file: "" }))] };
        const start = startingPick(known, profile.character);
        setCatalogue(cat);
        setParts(installed);
        setHasCharacter(profile.character !== null);
        setSaved(start);
        setPick(start);
        setTab(profile.character ? "wardrobe" : "who");
        setLoaded(true);
      })
      .catch((e: unknown) => onError(String(e)));
  }, [onError]);

  // Shown again: the collections installed meanwhile are read again. Picks and saved stay as they are.
  const wasActive = useRef(active);
  useEffect(() => {
    const returned = active && !wasActive.current;
    wasActive.current = active;
    if (returned && loaded) listLookParts().then(setParts).catch(() => undefined);
  }, [active, loaded]);

  useEffect(() => {
    if (!signedIn) {
      setLoaded(false);
      setCatalogue(null);
      setPick(null);
      return;
    }
    if (active && !loaded) load();
  }, [signedIn, active, loaded, load]);

  async function save() {
    if (!pick) return;
    onError(null);
    setSaving(true);
    setStatus(null);
    try {
      await accountSetCharacter(saveBody(pick));
      setSaved(pick);
      setHasCharacter(true);
      setStatus(alsoStream ? await setStream(pick.model) : "Saved. Your next game uses it.");
    } catch (e) {
      onError(String(e));
    } finally {
      setSaving(false);
    }
  }

  if (!signedIn) {
    return (
      <Alert color="amber" title="Sign in to make your character" m="xl">
        <Group gap="sm">
          <Text size="sm">Your character goes with your account, so you are the same in every world.</Text>
          <Button size="xs" onClick={onSignIn} disabled={locked}>
            Sign in
          </Button>
        </Group>
      </Alert>
    );
  }
  if (!catalogue || !pick || !saved) {
    return (
      <Group p="xl" gap="sm">
        <Loader size="sm" />
        <Text c="dimmed">Loading the cast…</Text>
      </Group>
    );
  }
  const wearing = Object.fromEntries(
    SLOTS.flatMap(([s]) => {
      const w = wearablesOf(catalogue, parts).find((x) => x.id === pick.wear[s]);
      return w ? [[s, w.name]] : [];
    }),
  ) as Partial<Record<Slot, string>>;
  const who = catalogue.characters.find((c) => c.model === pick.model);
  return (
    <CharacterEditor
      catalogue={catalogue}
      parts={parts}
      pick={pick}
      onPick={(next) => {
        setPick(next);
        setStatus(null);
      }}
      tab={tab}
      onTab={setTab}
      slot={slot}
      onSlot={setSlot}
      hasCharacter={hasCharacter}
      dirty={!samePick(pick, saved)}
      saving={saving}
      status={status}
      alsoStream={alsoStream}
      onAlsoStream={setAlsoStream}
      looks={looks}
      onLooks={(l) => {
        setLooks(l);
        writeLooks(l);
      }}
      onSave={() => void save()}
      onUndo={() => {
        setPick(saved);
        setStatus("Put back as saved.");
      }}
      inventory={
        INVENTORY_TAB && <Loadout
          active={active && tab === "inventory"}
          wearing={wearing}
          you={who ? <Turntable model={who.model} worn={wornOf(pick, catalogue)} size={{ w: 200, h: 260 }} fallback={<Portrait member={who} size={160} />} /> : null}
          onOpen={(s) => {
            setTab("wardrobe");
            setSlot(s);
          }}
          onError={onError}
        />
      }
    />
  );
}

/** Sets Stream's character to `model`; the answer is the line shown after the save. */
async function setStream(model: string): Promise<string> {
  try {
    const now = await getStreamSettings();
    if (now.running) return "Saved. Stream is running, so its character was not changed.";
    await saveStreamSettings({ model });
    return "Saved, and Stream will use it too.";
  } catch (e) {
    return `Saved. Stream's character was not changed: ${String(e)}`;
  }
}
