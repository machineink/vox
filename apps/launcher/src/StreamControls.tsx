// The Stream page's controls: the allow-listed keys of the stream's settings file, as cards. Each
// control saves when it changes (no Save button). Rust checks every value and refuses the save on a
// bad one; the page shows the reason. Editing is off while Stream runs: the file is Stream's own
// then, and its control page is the way to change things (the page has a button for it).
// StreamPage.tsx owns the reading and saving; this draws them.

import { Alert, Code, Group, Slider, SegmentedControl, Stack, Switch, Text, TextInput } from "@mantine/core";
import { useEffect, useState, type KeyboardEvent } from "react";
import {
  STREAM_BACKGROUNDS,
  STREAM_CONTROL_URL,
  STREAM_WEBCAM_FPS,
    webcamSizeOptions,
  STREAM_FRAMINGS,
  STREAM_GATE,
  STREAM_LIP_MODES,
  flagOn,
  fileNumber,
  type StreamSettings,
  type StreamCamera,
} from "./api";
import { Card, Row, useTwoColumns } from "./settings/parts";

interface Props {
  s: StreamSettings;
  /** Resolves to whether the file took the change. */
  save: (changes: Record<string, string>) => Promise<boolean>;
  /** The virtual camera on this system; null until it is read. */
  camera: StreamCamera | null;
}

export function StreamControls({ s, save, camera }: Props) {
  const twoColumns = useTwoColumns();
  const v = s.values;
  const off = s.running;
  // The stream shows its HUD unless the file says hud=false (configure.rs).
  const hudShown = flagOn(v, "hud", true);

  return (
    <Stack gap="md">
      {!s.found && <Text size="sm" c="dimmed">There is no settings file yet. Saving a setting here makes it.</Text>}

      <div style={{ display: "grid", gridTemplateColumns: twoColumns ? "minmax(0, 1fr) minmax(0, 1fr)" : "minmax(0, 1fr)", gap: 16, alignItems: "start" }}>
        <Stack gap="md" style={{ minWidth: 0 }}>
          <Card title="Picture">
            <Row first stacked label="Background">
              <SegmentedControl
                aria-label="Background"
                disabled={off}
                data={STREAM_BACKGROUNDS}
                value={v.background ?? "green"}
                onChange={(value) => save({ background: value })}
              />
            </Row>
            <Row stacked label="Framing">
              <SegmentedControl
                aria-label="Framing"
                disabled={off}
                data={STREAM_FRAMINGS}
                value={v.framing ?? "0"}
                onChange={(value) => save({ framing: value })}
              />
            </Row>
            {camera && !camera.ready && (
              <Alert color="amber" title="No camera yet" my="sm" style={{ minWidth: 0 }}>
                <Text size="sm">{camera.note}</Text>
                {camera.command && (
                  <Code block mt="xs" style={{ whiteSpace: "pre-wrap", wordBreak: "break-all" }}>
                    {camera.command}
                  </Code>
                )}
              </Alert>
            )}
            <Row label="Webcam output" hint={camera?.name ? `Sends the picture to the camera called ${camera.name}.` : "Sends the picture to a virtual camera."}>
              <Switch
                aria-label="Webcam output"
                disabled={off}
                checked={flagOn(v, "webcam", false)}
                onChange={(e) => save({ webcam: String(e.currentTarget.checked) })}
              />
            </Row>
            <Row stacked label="Camera size" hint="How big the picture is">
              <SegmentedControl
                aria-label="Camera size"
                disabled={off}
                data={webcamSizeOptions(v.webcam_size)}
                value={v.webcam_size ?? "1280x720"}
                onChange={(value) => save({ webcam_size: value })}
              />
            </Row>
            <Row stacked label="Camera speed" hint="Frames a second">
              <SegmentedControl
                aria-label="Camera speed"
                disabled={off}
                data={STREAM_WEBCAM_FPS}
                value={v.webcam_fps ?? "60"}
                onChange={(value) => save({ webcam_fps: value })}
              />
            </Row>
            <Row label="Camera name" hint={camera && camera.ready ? camera.note : "The name apps list for Stream's camera."}>
              <Text size="sm" fw={600}>
                {camera?.name ?? "None"}
              </Text>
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
                min={STREAM_GATE.min}
                max={STREAM_GATE.max}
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
                data={STREAM_LIP_MODES}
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
            <Row first label="Control page" hint={STREAM_CONTROL_URL} />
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
