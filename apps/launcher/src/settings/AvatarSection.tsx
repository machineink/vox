// Settings · Stream & OBS (mock 7): the allow-listed keys of Vox Avatar's settings file. Each control
// saves when it changes (the mock has no Save button). Rust checks every value and refuses the save
// on a bad one; the page shows the reason. Editing is off while the avatar runs: its control page
// is the way to change settings then.

import { Alert, Group, Slider, SegmentedControl, Stack, Switch, Text, TextInput } from "@mantine/core";
import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  AVATAR_BACKGROUNDS,
  AVATAR_CONTROL_ADDRESS,
  AVATAR_CONTROL_URL,
  AVATAR_FRAMINGS,
  AVATAR_GATE,
  AVATAR_LIP_MODES,
  flagOn,
  fileNumber,
  getAvatarSettings,
  saveAvatarSettings,
  type AvatarSettings,
} from "../api";
import { Card, Head, Row, useTwoColumns } from "./parts";

interface Props {
  /** Whether the Settings page is the one shown: the file is read again each time it is. */
  active: boolean;
  onError: (message: string | null) => void;
}

export function AvatarSection({ active, onError }: Props) {
  const [s, setS] = useState<AvatarSettings | null>(null);
  const twoColumns = useTwoColumns();
  // Each read and save takes a number; only the newest request may set the page. Without this a
  // slow older answer could overwrite a newer one.
  const latest = useRef(0);

  const read = useCallback(() => {
    const id = ++latest.current;
    getAvatarSettings()
      .then((next) => {
        if (id === latest.current) setS(next);
      })
      .catch((e: unknown) => onError(String(e)));
  }, [onError]);

  useEffect(() => {
    if (active) read();
  }, [active, read]);

  // Resolves to whether the file took the change. A refused save shows its reason and the file is
  // read again, so the page shows what the file holds.
  const save = useCallback(
    (changes: Record<string, string>): Promise<boolean> => {
      onError(null);
      const id = ++latest.current;
      return saveAvatarSettings(changes).then(
        (next) => {
          if (id === latest.current) setS(next);
          return true;
        },
        (e: unknown) => {
          onError(String(e));
          // The save's error is the one shown, so a failed re-read is not reported here.
          getAvatarSettings()
            .then((next) => {
              if (id === latest.current) setS(next);
            })
            .catch(() => undefined);
          return false;
        },
      );
    },
    [onError],
  );

  if (!s) {
    return (
      <>
        <Head title="Stream & OBS" sub="Vox Avatar's settings file (avatar_settings.txt)." />
        <Text c="dimmed">Reading the settings.</Text>
      </>
    );
  }

  const v = s.values;
  const off = s.running;
  // The avatar shows its HUD unless the file says hud=false (configure.rs).
  const hudShown = flagOn(v, "hud", true);

  return (
    <Stack gap="md">
      <Head
        title="Stream & OBS"
        sub="Vox Avatar's settings file (avatar_settings.txt), edited here while it is closed. Keys the launcher doesn't edit are left as they are."
      />
      {off && (
        <Alert color="amber" title="Vox Avatar is running">
          Close it to change these settings, or use its control page at {AVATAR_CONTROL_ADDRESS}.
        </Alert>
      )}
      {!s.found && <Text size="sm" c="dimmed">There is no settings file yet. Saving a setting here creates it.</Text>}

      <div style={{ display: "grid", gridTemplateColumns: twoColumns ? "minmax(0, 1fr) minmax(0, 1fr)" : "minmax(0, 1fr)", gap: 16, alignItems: "start" }}>
        <Stack gap="md" style={{ minWidth: 0 }}>
          <Card title="Picture">
            <Row first stacked label="Background">
              <SegmentedControl
                aria-label="Background"
                disabled={off}
                data={AVATAR_BACKGROUNDS}
                value={v.background ?? "green"}
                onChange={(value) => save({ background: value })}
              />
            </Row>
            <Row stacked label="Framing">
              <SegmentedControl
                aria-label="Framing"
                disabled={off}
                data={AVATAR_FRAMINGS}
                value={v.framing ?? "0"}
                onChange={(value) => save({ framing: value })}
              />
            </Row>
            <Row label="Webcam output" hint="Windows only: a virtual camera">
              <Switch
                aria-label="Webcam output"
                disabled={off}
                checked={flagOn(v, "webcam", false)}
                onChange={(e) => save({ webcam: String(e.currentTarget.checked) })}
              />
            </Row>
            <Row label="Hide on-screen info" hint="Before going live">
              <Switch
                aria-label="Hide on-screen info"
                disabled={off}
                checked={!hudShown}
                onChange={(e) => save({ hud: e.currentTarget.checked ? "false" : "true" })}
              />
            </Row>
          </Card>

          <Card title="Microphone">
            <TextSetting
              label="Device"
              hint="The microphone's name. Empty uses the default device."
              value={v.mic ?? ""}
              disabled={off}
              onSave={(text) => save({ mic: text })}
            />
            <Row stacked label="Noise gate" hint="The level the mouth opens at">
              <Dial
                label="Noise gate"
                value={fileNumber(v.gate_db)}
                min={AVATAR_GATE.min}
                max={AVATAR_GATE.max}
                step={1}
                show={(n) => `${n} dB`}
                disabled={off}
                onSave={(n) => save({ gate_db: String(n) })}
              />
            </Row>
            <Row stacked label="Lip-sync style" hint="Visemes suit most streams">
              <SegmentedControl
                aria-label="Lip-sync style"
                disabled={off}
                data={AVATAR_LIP_MODES}
                value={v.lip_mode ?? "Visemes"}
                onChange={(value) => save({ lip_mode: value })}
              />
            </Row>
            <Row label="Vowels" hint="Set once the microphone's vowels are calibrated">
              <Text size="sm" fw={600}>
                {s.vowels ? "set" : "not set"}
              </Text>
            </Row>
          </Card>
        </Stack>

        <Stack gap="md" style={{ minWidth: 0 }}>
          <Card title="Behaviour">
            <Row first label="Voice reactions">
              <Switch
                aria-label="Voice reactions"
                disabled={off}
                checked={flagOn(v, "reactions", true)}
                onChange={(e) => save({ reactions: String(e.currentTarget.checked) })}
              />
            </Row>
            <Row label="Body language from your voice" hint="Nods, beats, question tilt">
              <Switch
                aria-label="Body language from your voice"
                disabled={off}
                checked={flagOn(v, "body_language", true)}
                onChange={(e) => save({ body_language: String(e.currentTarget.checked) })}
              />
            </Row>
            <Row label="Talk on its own" hint="Mouth moves with your mic">
              <Switch
                aria-label="Talk on its own"
                disabled={off}
                checked={flagOn(v, "auto_talk", true)}
                onChange={(e) => save({ auto_talk: String(e.currentTarget.checked) })}
              />
            </Row>
            <Row label="Bop to the beat">
              <Switch
                aria-label="Bop to the beat"
                disabled={off}
                checked={flagOn(v, "bop", false)}
                onChange={(e) => save({ bop: String(e.currentTarget.checked) })}
              />
            </Row>
            <Row stacked label="Doze after" hint="Quiet seconds">
              <Dial
                label="Doze after"
                value={fileNumber(v.sleep_after)}
                min={0}
                max={600}
                step={5}
                show={(n) => `${n} s`}
                disabled={off}
                onSave={(n) => save({ sleep_after: String(n) })}
              />
            </Row>
          </Card>

          <Card title="Chat">
            <TextSetting
              label="Twitch channel"
              hint="Throws and dress-up need it"
              value={v.twitch_channel ?? ""}
              disabled={off}
              onSave={(text) => save({ twitch_channel: text })}
            />
            <TextSetting
              label="Kick channel"
              hint="A channel name, or a chatroom number"
              value={v.kick_channel ?? ""}
              disabled={off}
              onSave={(text) => save({ kick_channel: text })}
            />
          </Card>

          <Card title="In OBS">
            <Row first label="Control page" hint={AVATAR_CONTROL_URL} />
          </Card>
        </Stack>
      </div>
    </Stack>
  );
}

/**
 * A number from the file on a slider. It shows "not set" while the file has no value and the
 * player has not moved it; a move saves when the slider is let go, so a drag is one save.
 */
function Dial({
  label,
  value,
  min,
  max,
  step,
  show,
  disabled,
  onSave,
}: {
  label: string;
  value: number | null;
  min: number;
  max: number;
  step: number;
  show: (n: number) => string;
  disabled: boolean;
  onSave: (n: number) => Promise<boolean>;
}) {
  const [now, setNow] = useState(value ?? min);
  const [moved, setMoved] = useState(false);
  useEffect(() => {
    if (value !== null) setNow(value);
  }, [value]);
  // A refused save puts the slider back where the file has it.
  const commit = (n: number) => {
    void onSave(n).then((ok) => {
      if (!ok) {
        setNow(value ?? min);
        setMoved(false);
      }
    });
  };
  // A file value outside the slider's range sits at the end of it, and the label says so too.
  const shown = Math.min(max, Math.max(min, now));
  const text = value === null && !moved ? "not set" : show(shown);
  return (
    <Group gap="sm" wrap="nowrap">
      <Slider
        aria-label={label}
        w={180}
        min={min}
        max={max}
        step={step}
        disabled={disabled}
        value={shown}
        onChange={(n) => {
          setMoved(true);
          setNow(n);
        }}
        onChangeEnd={commit}
        label={null}
      />
      <Text size="sm" c="dimmed" miw={84} ta="right" style={{ whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>
        {text}
      </Text>
    </Group>
  );
}

/** A text setting: saved when the field is left or Enter is pressed, and only if it changed. */
function TextSetting({
  label,
  hint,
  value,
  disabled,
  onSave,
}: {
  label: string;
  hint: string;
  value: string;
  disabled: boolean;
  onSave: (text: string) => void;
}) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    if (text !== value) onSave(text);
  };
  return (
    <Row stacked label={label} hint={hint}>
      <TextInput
        aria-label={label}
        w={220}
        maxLength={128}
        disabled={disabled}
        value={text}
        onChange={(e) => setText(e.currentTarget.value)}
        onBlur={commit}
        onKeyDown={(e: KeyboardEvent<HTMLInputElement>) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
      />
    </Row>
  );
}
