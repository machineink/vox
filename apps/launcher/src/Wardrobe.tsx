// The Wardrobe tab: who you are and what you wear, in all six places, from the game and from the
// collections you have installed. It saves to your account, like the Character tab, so the next
// game uses it. `WardrobeEditor` has no calls in it (so it can be rendered to markup in a test);
// `Wardrobe` loads and saves.

import { Alert, Button, Group, Loader, Paper, Select, Stack, Text, Title } from "@mantine/core";
import { useCallback, useEffect, useState } from "react";
import { accountCatalogue, accountProfile, accountSetCharacter, listLookParts, type Catalogue, type LookParts, type Slot } from "./api";
import { ALL_SLOTS } from "./cast";
import { beings, body, visibilityNote, wearables, worn, type Wearable } from "./dress";

interface EditorProps {
  catalogue: Catalogue;
  parts: LookParts[];
  model: string;
  bySlot: Partial<Record<Slot, string>>;
  unknown: string[];
  dirty: boolean;
  saving: boolean;
  status: string | null;
  onModel: (model: string) => void;
  onWear: (slot: Slot, id: string | null) => void;
  onSave: () => void;
}

const NOTHING = "";

function label(w: Wearable): string {
  return w.from ? `${w.label} (${w.from})` : w.label;
}

export function WardrobeEditor({ catalogue, parts, model, bySlot, unknown, dirty, saving, status, onModel, onWear, onSave }: EditorProps) {
  const options = wearables(catalogue, parts);
  const who = beings(catalogue, parts);
  const emotes = parts.flatMap((p) => p.emotes.map((e) => ({ ...e, from: p.name })));
  const note = visibilityNote([...Object.values(bySlot), ...unknown], model);
  return (
    <Paper p="xl">
      <Stack>
        <Group justify="space-between">
          <Title order={2} size="h4">
            Wardrobe
          </Title>
          <Button onClick={onSave} loading={saving} disabled={!dirty || saving}>
            Save
          </Button>
        </Group>
        <Text size="sm" c="dimmed">
          Pick who you are and what you wear. Add more in Collections. Your choice goes with your account.
        </Text>
        <Select
          label="Who you are"
          data={who.map((b) => ({ value: b.model, label: b.from ? `${b.label} (${b.from})` : b.label }))}
          value={model}
          onChange={(v) => v && onModel(v)}
          allowDeselect={false}
          searchable
        />
        {ALL_SLOTS.map(([slot, name]) => (
          <Select
            key={slot}
            label={name}
            placeholder="Nothing"
            clearable
            data={options[slot].map((w) => ({ value: w.id, label: label(w) }))}
            value={bySlot[slot] ?? NOTHING}
            onChange={(v) => onWear(slot, v ? v : null)}
            disabled={options[slot].length === 0}
            description={options[slot].length === 0 ? "Nothing to wear here yet." : undefined}
          />
        ))}
        {unknown.length > 0 && (
          <Text size="sm" c="dimmed">
            You also wear {unknown.length} thing{unknown.length === 1 ? "" : "s"} from a collection that is not installed here. They stay on until you change them in the collection's own place.
          </Text>
        )}
        {parts.length === 0 && <Text size="sm">You have no collections yet. Open Collections to add one.</Text>}
        {emotes.length > 0 && (
          <div>
            <Text fw={600}>Emotes you have added</Text>
            <Text size="sm" c="dimmed">
              {emotes.map((e) => `${e.label} (${e.from})`).join(", ")}. Find them on the emote wheel in the game.
            </Text>
          </div>
        )}
        {note && (
          <Text size="sm" c="dimmed">
            {note}
          </Text>
        )}
        {status && <Text size="sm">{status}</Text>}
      </Stack>
    </Paper>
  );
}

interface Props {
  signedIn: boolean;
  locked: boolean;
  onSignIn: () => void;
  /** The tab is showing: read when it first does. */
  active: boolean;
  onError: (message: string | null) => void;
}

export function Wardrobe({ signedIn, locked, onSignIn, active, onError }: Props) {
  const [catalogue, setCatalogue] = useState<Catalogue | null>(null);
  const [parts, setParts] = useState<LookParts[]>([]);
  const [model, setModel] = useState("");
  const [bySlot, setBySlot] = useState<Partial<Record<Slot, string>>>({});
  const [unknown, setUnknown] = useState<string[]>([]);
  const [saved, setSaved] = useState("");
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);

  const load = useCallback(() => {
    Promise.all([accountCatalogue(), accountProfile(), listLookParts()])
      .then(([cat, profile, installed]) => {
        const options = wearables(cat, installed);
        const c = profile.character ?? { model: cat.characters[0]?.model ?? "", wear: [] };
        const w = worn(c.wear, options);
        setCatalogue(cat);
        setParts(installed);
        setModel(c.model);
        setBySlot(w.bySlot);
        setUnknown(w.unknown);
        setSaved(JSON.stringify(body(c.model, w.bySlot, w.unknown)));
        setLoaded(true);
      })
      .catch((e: unknown) => onError(String(e)));
  }, [onError]);

  useEffect(() => {
    if (!signedIn) {
      setLoaded(false);
      setCatalogue(null);
      return;
    }
    // read again each time the tab is shown: a collection may have been added meanwhile
    if (active) load();
  }, [signedIn, active, load]);

  const current = body(model, bySlot, unknown);
  async function save() {
    onError(null);
    setSaving(true);
    setStatus(null);
    try {
      await accountSetCharacter(current);
      setSaved(JSON.stringify(current));
      setStatus("Saved.");
    } catch (e) {
      onError(String(e));
    } finally {
      setSaving(false);
    }
  }

  if (!signedIn) {
    return (
      <Alert color="amber" title="Sign in to open your wardrobe" m="xl">
        <Group gap="sm">
          <Text size="sm">Your wardrobe goes with your account.</Text>
          <Button size="xs" onClick={onSignIn} disabled={locked}>
            Sign in
          </Button>
        </Group>
      </Alert>
    );
  }
  if (!catalogue || !loaded) {
    return (
      <Group p="xl" gap="sm">
        <Loader size="sm" />
        <Text c="dimmed">Opening your wardrobe…</Text>
      </Group>
    );
  }
  return (
    <WardrobeEditor
      catalogue={catalogue}
      parts={parts}
      model={model}
      bySlot={bySlot}
      unknown={unknown}
      dirty={JSON.stringify(current) !== saved}
      saving={saving}
      status={status}
      onModel={(m) => {
        setStatus(null);
        setModel(m);
      }}
      onWear={(slot, id) => {
        setStatus(null);
        setBySlot((prev) => {
          const next = { ...prev };
          if (id) next[slot] = id;
          else delete next[slot];
          return next;
        });
      }}
      onSave={() => void save()}
    />
  );
}
