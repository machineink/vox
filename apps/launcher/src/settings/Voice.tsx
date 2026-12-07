// Voice & audio: voice.json in the cards of the voice settings and the devices and volume. Rust
// checks every field again on save; the labels say what each field takes.

import { Group, NativeSelect, NumberInput, Stack, Switch, TextInput } from "@mantine/core";
import type { VoiceSettings } from "../api";
import type { Draft } from "./draft";
import { Card, Head, Row } from "./parts";

interface Props {
  draft: Draft;
  folder: string;
  edit: (change: (d: Draft) => Draft) => void;
}

export function Voice({ draft, folder, edit }: Props) {
  const s = draft.settings;
  const setVoice = (change: Partial<VoiceSettings>) =>
    edit((d) => ({ ...d, settings: { ...d.settings, voice: { ...d.settings.voice, ...change } } }));

  return (
    <Stack gap="md">
      <Head title="Voice & audio" sub={`Saved to voice.json in ${folder}.`} />
      <Card title="Voice chat">
        <Row first label="Voice chat on">
          <Switch aria-label="Voice chat on" checked={s.voice.enabled} onChange={(e) => setVoice({ enabled: e.currentTarget.checked })} />
        </Row>
        <Row label="Push to talk">
          <Switch aria-label="Push to talk" checked={s.voice.ptt} onChange={(e) => setVoice({ ptt: e.currentTarget.checked })} />
        </Row>
        <Row label="Channel" hint="Nearby players, or your raid party">
          <NativeSelect
            aria-label="Channel"
            value={String(s.voice.channel)}
            data={[
              { value: "0", label: "Nearby" },
              { value: "1", label: "Raid party" },
            ]}
            onChange={(e) => setVoice({ channel: Number(e.currentTarget.value) })}
          />
        </Row>
      </Card>
      <Card title="Devices and volume">
        <Group grow align="flex-start" mb="sm">
          <NumberInput
            label="Microphone gain"
            description="0 to 4"
            min={0}
            max={4}
            step={0.1}
            decimalScale={2}
            value={s.voice.in_gain}
            onChange={(v) => typeof v === "number" && setVoice({ in_gain: v })}
          />
          <NumberInput
            label="Volume"
            description="0 to 1"
            min={0}
            max={1}
            step={0.05}
            decimalScale={2}
            value={s.voice.out_gain}
            onChange={(v) => typeof v === "number" && setVoice({ out_gain: v })}
          />
        </Group>
        <Group grow align="flex-start">
          <TextInput
            label="Microphone"
            description="Part of the device's name. Empty uses the system's default."
            value={s.voice.device_in ?? ""}
            maxLength={128}
            onChange={(e) => setVoice({ device_in: e.currentTarget.value || null })}
          />
          <TextInput
            label="Speakers"
            description="Part of the device's name. Empty uses the system's default."
            value={s.voice.device_out ?? ""}
            maxLength={128}
            onChange={(e) => setVoice({ device_out: e.currentTarget.value || null })}
          />
        </Group>
      </Card>
    </Stack>
  );
}
