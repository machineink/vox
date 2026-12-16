// The Character tab of the Vox page: who you are in Vox, and what you wear. With no character yet
// it is a wizard (who, outfit, wear, review); with one it is a single page to change it, and a
// button starts the wizard again for a new one. Saving writes the account's character (the same
// one vox.fail/create sets), so the next PLAY uses it; a switch also sets Vox Avatar's model.
// `CharacterEditor` is the page with no calls in it (so it can be rendered to markup in a test);
// `Character` loads and saves.

import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  Group,
  Image,
  Loader,
  Paper,
  SimpleGrid,
  Stack,
  Text,
  Title,
  UnstyledButton,
} from "@mantine/core";
import { useCallback, useEffect, useState } from "react";
import {
  accountCatalogue,
  accountProfile,
  accountSetCharacter,
  getAvatarSettings,
  saveAvatarSettings,
  type CastMember,
  type Catalogue,
} from "./api";
import {
  GROUPS,
  SLOTS,
  familiesOf,
  familyOf,
  itemName,
  moveStep,
  samePick,
  saveBody,
  startingPick,
  stepsFor,
  type Family,
  type Pick,
  type Step,
} from "./cast";
import { loadPortrait } from "./portraits";
import { Turntable } from "./preview/Turntable";
import type { Worn } from "./preview/placement";

type Mode = "edit" | "wizard";

interface EditorProps {
  catalogue: Catalogue;
  pick: Pick;
  onPick: (pick: Pick) => void;
  mode: Mode;
  step: Step;
  onStep: (step: Step) => void;
  /** The account already has a character: the wizard can be left, and Save needs a change. */
  hasCharacter: boolean;
  dirty: boolean;
  saving: boolean;
  /** A line after a save ("Saved."), or null. */
  status: string | null;
  alsoAvatar: boolean;
  onAlsoAvatar: (on: boolean) => void;
  onSave: () => void;
  /** Edit: start the wizard. Wizard: leave it, back to editing. */
  onSwitch: () => void;
}

const STEP_TITLES: Record<Step, string> = {
  who: "Pick someone to be",
  outfit: "Pick an outfit",
  wear: "Pick something to wear",
  review: "Look right?",
};

export function CharacterEditor(p: EditorProps) {
  const { catalogue, pick, mode, step } = p;
  const who = catalogue.characters.find((c) => c.model === pick.model);
  const steps = stepsFor(catalogue, pick.model);
  const at = steps.indexOf(step);
  const last = step === "review";

  return (
    <Group align="flex-start" gap="xl" wrap="nowrap" p="xl">
      <Preview who={who} pick={pick} catalogue={catalogue} />
      <Stack gap="lg" style={{ flex: 1, minWidth: 0 }}>
        <Group justify="space-between" align="flex-start" wrap="nowrap">
          <div>
            <Title order={2}>
              {mode === "wizard" ? (p.hasCharacter ? "A new character" : "Make your character") : "Your character"}
            </Title>
            <Text c="dimmed" size="sm">
              {mode === "wizard"
                ? `Step ${at + 1} of ${steps.length}: ${STEP_TITLES[step]}`
                : "Change who you are, or what you wear. It takes effect the next time you play."}
            </Text>
          </div>
          {mode === "edit" ? (
            <Button variant="default" size="xs" onClick={p.onSwitch} style={{ flex: "none" }}>
              New character
            </Button>
          ) : (
            p.hasCharacter && (
              <Button variant="default" size="xs" onClick={p.onSwitch} style={{ flex: "none" }}>
                Cancel
              </Button>
            )
          )}
        </Group>

        {mode === "edit" ? (
          <>
            <Who {...p} />
            <Outfit {...p} />
            <Wear {...p} />
            <Group>
              <Button onClick={p.onSave} loading={p.saving} disabled={!p.dirty}>
                Save character
              </Button>
              {p.status && (
                <Text c="dimmed" size="sm" role="status">
                  {p.status}
                </Text>
              )}
            </Group>
            <AvatarSwitch {...p} />
          </>
        ) : (
          <>
            {step === "who" && <Who {...p} />}
            {step === "outfit" && <Outfit {...p} />}
            {step === "wear" && <Wear {...p} />}
            {step === "review" && (
              <Stack gap="xs">
                <Text>
                  You are <b>{familyName(catalogue, pick.model, who)}</b>
                  {who?.outfit ? ` (${who.outfit})` : ""}.
                </Text>
                <WornList pick={pick} catalogue={catalogue} />
                <AvatarSwitch {...p} />
              </Stack>
            )}
            <Group>
              <Button variant="default" disabled={at <= 0} onClick={() => p.onStep(moveStep(catalogue, pick.model, step, -1))}>
                Back
              </Button>
              {last ? (
                <Button onClick={p.onSave} loading={p.saving}>
                  {p.hasCharacter ? "Save new character" : "Create character"}
                </Button>
              ) : (
                <Button onClick={() => p.onStep(moveStep(catalogue, pick.model, step, 1))}>Next</Button>
              )}
            </Group>
          </>
        )}
      </Stack>
    </Group>
  );
}

function familyName(catalogue: Catalogue, model: string, who: CastMember | undefined): string {
  const family = familyOf(catalogue, model);
  return family?.[0].family_name ?? who?.family_name ?? who?.name ?? model;
}

function Preview({ who, pick, catalogue }: { who: CastMember | undefined; pick: Pick; catalogue: Catalogue }) {
  return (
    <Paper p="md" w={260} miw={260} withBorder style={{ position: "sticky", top: 16 }}>
      <Stack gap="xs" align="center">
        {who && (
          <Turntable
            model={who.model}
            worn={wornOf(pick, catalogue)}
            size={{ w: 228, h: 300 }}
            fallback={<Portrait member={who} size={200} />}
          />
        )}
        <Text fw={700}>{who ? familyName(catalogue, pick.model, who) : ""}</Text>
        {who?.outfit && (
          <Text size="xs" c="dimmed">
            {who.outfit}
          </Text>
        )}
        <WornList pick={pick} catalogue={catalogue} />
      </Stack>
    </Paper>
  );
}

/** What is worn as the turntable takes it: one per slot, in slot order, with its model's path. */
export function wornOf(pick: Pick, catalogue: Catalogue): Worn[] {
  return SLOTS.flatMap(([slot]) => {
    const item = catalogue.wardrobe.find((w) => w.id === pick.wear[slot]);
    return item ? [{ slot, id: item.id, file: item.file }] : [];
  });
}

function WornList({ pick, catalogue }: { pick: Pick; catalogue: Catalogue }) {
  return (
    <Stack gap={2} aria-label="What you wear">
      {SLOTS.map(([slot]) => {
        const item = catalogue.wardrobe.find((w) => w.id === pick.wear[slot]);
        return (
          <Text key={slot} size="xs" c="dimmed">
            {slot}: {item ? itemName(item) : "nothing"}
          </Text>
        );
      })}
    </Stack>
  );
}

function Who({ catalogue, pick, onPick }: EditorProps) {
  const open = familyOf(catalogue, pick.model);
  return (
    <>
      {GROUPS.map(([group, label]) => {
        const families = familiesOf(catalogue.characters.filter((c) => c.group === group));
        if (!families.length) return null;
        return (
          <Stack key={group} gap="xs">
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
    </>
  );
}

function Outfit({ catalogue, pick, onPick }: EditorProps) {
  const open = familyOf(catalogue, pick.model);
  if (!open || open.length < 2) return null;
  return (
    <Stack gap={4}>
      <Text fz="sm" fw={700} id="outfit-label">
        {open[0].family_name ?? open[0].name}: outfit
      </Text>
      <Chip.Group multiple={false} value={pick.model} onChange={(v) => v && onPick({ ...pick, model: v })}>
        <Group gap={6} role="group" aria-labelledby="outfit-label">
          {open.map((c) => (
            <Chip key={c.model} value={c.model} size="sm">
              {c.outfit ?? c.name}
            </Chip>
          ))}
        </Group>
      </Chip.Group>
    </Stack>
  );
}

function Wear({ catalogue, pick, onPick }: EditorProps) {
  return (
    <>
      {SLOTS.map(([slot, label]) => (
        <Stack key={slot} gap="xs">
          <Title order={3} fz="md" id={`${slot}-h`}>
            {label}
          </Title>
          <Chip.Group
            multiple={false}
            value={pick.wear[slot] ?? ""}
            onChange={(v) => onPick({ ...pick, wear: { ...pick.wear, [slot]: v || undefined } })}
          >
            <Group gap={6} role="group" aria-labelledby={`${slot}-h`}>
              <Chip value="" size="sm">
                Nothing
              </Chip>
              {catalogue.wardrobe
                .filter((w) => w.slot === slot)
                .map((w) => (
                  <Chip key={w.id} value={w.id} size="sm">
                    {itemName(w)}
                  </Chip>
                ))}
            </Group>
          </Chip.Group>
        </Stack>
      ))}
    </>
  );
}

function AvatarSwitch({ alsoAvatar, onAlsoAvatar }: EditorProps) {
  return (
    <Checkbox
      checked={alsoAvatar}
      onChange={(e) => onAlsoAvatar(e.currentTarget.checked)}
      label="Also use this character in Vox Avatar"
      description="Sets the avatar app's character when you save. Not changed while it is running."
    />
  );
}

function CastButton({ family, shown, picked, onPick }: { family: Family; shown: CastMember; picked: boolean; onPick: () => void }) {
  const name = family[0].family_name ?? family[0].name;
  const more = family.length > 1 ? `${family.length} outfits` : undefined;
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
    <Box
      w={size}
      h={size}
      style={{
        margin: "0 auto",
        borderRadius: 6,
        background: "var(--mantine-color-dark-5)",
        display: "grid",
        placeItems: "center",
      }}
      aria-hidden
    >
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
  /** Whether the tab is the one shown: the account's character is read again then. */
  active: boolean;
  onError: (message: string | null) => void;
}

export function Character({ signedIn, locked, onSignIn, active, onError }: Props) {
  const [catalogue, setCatalogue] = useState<Catalogue | null>(null);
  const [saved, setSaved] = useState<Pick | null>(null);
  const [hasCharacter, setHasCharacter] = useState(false);
  const [pick, setPick] = useState<Pick | null>(null);
  const [mode, setMode] = useState<Mode>("edit");
  const [step, setStep] = useState<Step>("who");
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [alsoAvatar, setAlsoAvatar] = useState(false);
  // Edits in progress are kept when the tab is shown again; only a first load or a sign-in reads.
  const [loaded, setLoaded] = useState(false);

  const load = useCallback(() => {
    Promise.all([accountCatalogue(), accountProfile()])
      .then(([cat, profile]) => {
        const start = startingPick(cat, profile.character);
        setCatalogue(cat);
        setHasCharacter(profile.character !== null);
        setSaved(start);
        setPick(start);
        setMode(profile.character ? "edit" : "wizard");
        setStep("who");
        setLoaded(true);
      })
      .catch((e: unknown) => onError(String(e)));
  }, [onError]);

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
      setMode("edit");
      setStep("who");
      setStatus(alsoAvatar ? await setAvatar(pick.model) : "Saved.");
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
  return (
    <CharacterEditor
      catalogue={catalogue}
      pick={pick}
      onPick={(next) => {
        setPick(next);
        setStatus(null);
      }}
      mode={mode}
      step={step}
      onStep={setStep}
      hasCharacter={hasCharacter}
      dirty={!samePick(pick, saved)}
      saving={saving}
      status={status}
      alsoAvatar={alsoAvatar}
      onAlsoAvatar={setAlsoAvatar}
      onSave={() => void save()}
      onSwitch={() => {
        // Editing starts the wizard from what you are; leaving it drops what it changed.
        if (mode === "wizard") setPick(saved);
        setMode(mode === "edit" ? "wizard" : "edit");
        setStep("who");
        setStatus(null);
      }}
    />
  );
}

/** Sets Vox Avatar's character to `model`; the answer is the line shown after the save. */
async function setAvatar(model: string): Promise<string> {
  try {
    const now = await getAvatarSettings();
    if (now.running) return "Saved. Vox Avatar is running, so its character was not changed.";
    await saveAvatarSettings({ model });
    return "Saved, and Vox Avatar will use it too.";
  } catch (e) {
    return `Saved. Vox Avatar's character was not changed: ${String(e)}`;
  }
}
