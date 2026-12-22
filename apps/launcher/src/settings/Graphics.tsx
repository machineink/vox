// Graphics & detail (mock 3): the preset card (detail, view distance, water, the intro) and the far
// field card (rings, march, download, memory, textures). The values are in settings.toml's [graphics]
// table; a value the controls cannot show stays in the list of other far settings (OtherFar below).

import { Button, Group, NativeSelect, SegmentedControl, SimpleGrid, Stack, Switch, Text, TextInput } from "@mantine/core";
import {
  DETAIL_OPTIONS,
  DISPLAY_BRIGHTNESS,
  DISPLAY_FPS,
  DISPLAY_WINDOWS,
  AA_OPTIONS,
  FAR_KEYS,
  UPSCALER_OPTIONS,
  UPSCALE_QUALITY_OPTIONS,
  settingsFarValueOk,
  type GameSettings,
} from "../api";
import { farListed, farSet, farShown, FAR_CONTROLS, type Draft } from "./draft";
import { Card, Head, Row, SliderValue, useTwoColumns } from "./parts";

interface Props {
  draft: Draft;
  /** The settings as the files had them when read: the intro switch goes back to that. */
  loaded: GameSettings;
  folder: string;
  edit: (change: (d: Draft) => Draft) => void;
}

export function Graphics({ draft, loaded, folder, edit }: Props) {
  const s = draft.settings;
  const detail = s.graphics.detail;
  const twoColumns = useTwoColumns();
  const shown = (key: string) => farShown(draft.far, key, detail);
  const setFar = (key: string, value: string | undefined) => edit((d) => ({ ...d, far: farSet(d.far, key, value) }));
  const setGraphics = (change: Partial<GameSettings["graphics"]>) =>
    edit((d) => ({ ...d, settings: { ...d.settings, graphics: { ...d.settings.graphics, ...change } } }));
  const display = s.display;
  const setDisplay = (change: Partial<GameSettings["display"]>) =>
    edit((d) => ({ ...d, settings: { ...d.settings, display: { ...d.settings.display, ...change } } }));

  return (
    <Stack gap="md">
      <Head
        title="Graphics & detail"
        sub={`Saved to settings.toml in ${folder}. The game reads it at start.`}
      />

      <SimpleGrid cols={twoColumns ? 2 : 1} spacing="md" verticalSpacing="md">
        <Stack gap="md">
          <Card title="Preset">
            <Row first label="Detail" hint="Sets everything below at once">
              <SegmentedControl
                size="xs"
                aria-label="Detail"
                value={detail ?? ""}
                data={DETAIL_OPTIONS}
                onChange={(value) => setGraphics({ detail: value })}
              />
              {detail !== null && (
                <Button size="xs" variant="default" onClick={() => setGraphics({ detail: null })}>
                  Automatic
                </Button>
              )}
            </Row>
            {detail === null && (
              <Text size="xs" c="dimmed" pb="sm">
                Automatic: the game picks for this computer (High on a desktop).
              </Text>
            )}
            <Row label="View distance" hint="How far full blocks are drawn">
              <SliderValue
                label="View distance"
                w={150}
                value={Number(shown("view_m"))}
                min={16}
                max={256}
                step={1}
                show={`${Math.round(Number(shown("view_m")))} m`}
                onChange={(v) => setFar("view_m", String(v))}
              />
            </Row>
            <Row label="Water" hint="Full: depth colour, waves and foam">
              <SegmentedControl
                size="xs"
                aria-label="Water"
                value={shown("water")}
                data={[
                  { value: "0", label: "Flat" },
                  { value: "1", label: "Lite" },
                  { value: "2", label: "Full" },
                ]}
                onChange={(v) => setFar("water", v)}
              />
            </Row>
            <Row label="Haze" hint="Off: clear air, fog only at the far edge">
              <Switch
                aria-label="Haze"
                checked={shown("haze") === "1"}
                onChange={(e) => setFar("haze", e.currentTarget.checked ? "1" : "0")}
              />
            </Row>
            <Row label="Clouds" hint="High marches the most; Flat is one layer, no march">
              <SegmentedControl
                size="xs"
                aria-label="Clouds"
                value={shown("clouds")}
                data={[
                  { value: "0", label: "Flat" },
                  { value: "1", label: "Lite" },
                  { value: "2", label: "Full" },
                  { value: "3", label: "High" },
                ]}
                onChange={(v) => setFar("clouds", v)}
              />
            </Row>
            <Row label="Cloud shadows" hint="Clouds' shadows drift over the ground">
              <Switch
                aria-label="Cloud shadows"
                checked={shown("cloud_shadows") === "1"}
                onChange={(e) => setFar("cloud_shadows", e.currentTarget.checked ? "1" : "0")}
              />
            </Row>
            <Row label="Studio intro" hint="The ink drop before the world">
              <Switch
                aria-label="Studio intro"
                checked={s.graphics.intro !== false}
                // On again goes back to what the file said unless it said off, so the file is not given a value it did not have.
                onChange={(e) =>
                  setGraphics({
                    intro: e.currentTarget.checked ? (loaded.graphics.intro === false ? true : loaded.graphics.intro) : false,
                  })
                }
              />
            </Row>
          </Card>

          <Card title="Anti-aliasing">
            <Row first label="Edge smoothing" hint="MSAA is best and heaviest; FXAA is lightest">
              <SegmentedControl
                size="xs"
                aria-label="Anti-aliasing"
                value={s.graphics.anti_aliasing ?? ""}
                data={AA_OPTIONS}
                onChange={(value) => setGraphics({ anti_aliasing: value })}
              />
              {s.graphics.anti_aliasing !== null && (
                <Button size="xs" variant="default" onClick={() => setGraphics({ anti_aliasing: null })}>
                  Automatic
                </Button>
              )}
            </Row>
            <Text size="xs" c="dimmed" pb="sm">
              {s.graphics.anti_aliasing === null
                ? "Automatic: MSAA, except Off on Low and the Steam Deck. "
                : ""}
              FXAA and SMAA are not used while an upscaler is on, and they switch off the experimental far ray march.
            </Text>
          </Card>

          <Card title="Upscaling">
            <Row first label="Upscaler" hint="Draws the game smaller, then sharpens it back up">
              <SegmentedControl
                size="xs"
                aria-label="Upscaler"
                value={s.graphics.upscaler ?? ""}
                data={UPSCALER_OPTIONS}
                onChange={(value) => setGraphics({ upscaler: value })}
              />
              {s.graphics.upscaler !== null && (
                <Button size="xs" variant="default" onClick={() => setGraphics({ upscaler: null })}>
                  Automatic
                </Button>
              )}
            </Row>
            {s.graphics.upscaler === null && (
              <Text size="xs" c="dimmed" pb="sm">
                Automatic: Off, except FSR 1 on the Steam Deck preset.
              </Text>
            )}
            {s.graphics.upscaler === "dlss" && (
              <Text size="xs" c="dimmed" pb="sm">
                DLSS needs an NVIDIA RTX graphics card. On any other card the game uses FSR 2 instead.
              </Text>
            )}
            {s.graphics.upscaler !== "off" && (
              <>
                <Row label="Quality mode" hint="Native is sharpest; Ultra Performance is fastest">
                  <SegmentedControl
                    size="xs"
                    aria-label="Quality mode"
                    value={s.graphics.upscale_quality ?? "quality"}
                    data={UPSCALE_QUALITY_OPTIONS}
                    onChange={(value) => setGraphics({ upscale_quality: value })}
                  />
                </Row>
                <Row label="Sharpness" hint="How crisp the stretched picture is">
                  <SliderValue
                    label="Sharpness"
                    w={150}
                    value={s.graphics.sharpness ?? 0.8}
                    min={0}
                    max={1}
                    step={0.1}
                    show={(s.graphics.sharpness ?? 0.8).toFixed(1)}
                    onChange={(v) => setGraphics({ sharpness: Math.round(v * 10) / 10 })}
                  />
                </Row>
              </>
            )}
            <Row label="Frame generation" hint="Shows a made-up frame between each pair the game draws, for smoother motion">
              <SegmentedControl
                size="xs"
                aria-label="Frame generation"
                value={s.graphics.frame_generation ?? "off"}
                data={[
                  { value: "off", label: "Off" },
                  { value: "on", label: "On" },
                ]}
                onChange={(value) => setGraphics({ frame_generation: value })}
              />
            </Row>
            {s.graphics.frame_generation === "on" && (
              <Text size="xs" c="dimmed" pb="sm">
                Needs FSR 2 or DLSS above, and vsync. The game then draws at half your screen's refresh rate, with a
                little more delay on your controls, and turns frame generation off by itself if it cannot keep that up.
                The HUD is not affected.
              </Text>
            )}
            <Text size="xs" c="dimmed" pb="sm">
              DLSS is NVIDIA's. NVIDIA and DLSS are trademarks of NVIDIA Corporation.
            </Text>
          </Card>

          <Card title="Display">
            <Row first label="Window">
              <SegmentedControl
                size="xs"
                aria-label="Window"
                value={display.window ?? ""}
                data={DISPLAY_WINDOWS.map((w) => ({ value: w, label: w.charAt(0).toUpperCase() + w.slice(1) }))}
                onChange={(value) => setDisplay({ window: value })}
              />
              {display.window !== null && (
                <Button size="xs" variant="default" onClick={() => setDisplay({ window: null })}>
                  Automatic
                </Button>
              )}
            </Row>
            <Row label="Frame limit">
              <SegmentedControl
                size="xs"
                aria-label="Frame limit"
                value={display.fps === null ? "" : String(display.fps)}
                data={DISPLAY_FPS.map((f) => ({ value: String(f), label: f === 0 ? "Off" : String(f) }))}
                onChange={(value) => setDisplay({ fps: Number(value) })}
              />
              {display.fps !== null && (
                <Button size="xs" variant="default" onClick={() => setDisplay({ fps: null })}>
                  Automatic
                </Button>
              )}
            </Row>
            <Row label="Brightness" hint="Exposure follows the sky; this nudges it">
              <SliderValue
                label="Brightness"
                w={150}
                value={display.brightness ?? 0}
                min={-DISPLAY_BRIGHTNESS}
                max={DISPLAY_BRIGHTNESS}
                step={0.1}
                show={display.brightness === null ? "Automatic" : `${display.brightness.toFixed(1)}`}
                onChange={(v) => setDisplay({ brightness: Math.round(v * 10) / 10 })}
              />
              {display.brightness !== null && (
                <Button size="xs" variant="default" onClick={() => setDisplay({ brightness: null })}>
                  Automatic
                </Button>
              )}
            </Row>
            <Text size="xs" c="dimmed" pb="sm">
              Automatic: the game decides. A value you set is saved in settings.toml's [display] table.
            </Text>
          </Card>
        </Stack>

        <Stack gap="md">
          <Card title="Far field (advanced)">
            <Row first label="Far rings" hint="Distant land as simplified tiles">
              <Switch
                aria-label="Far rings"
                checked={shown("far") === "1"}
                onChange={(e) => setFar("far", e.currentTarget.checked ? "1" : "0")}
              />
            </Row>
            <Row label="Ray march" hint="Experimental; off on most GPUs">
              <Switch
                aria-label="Ray march"
                checked={shown("march") === "1"}
                onChange={(e) => setFar("march", e.currentTarget.checked ? "1" : "0")}
              />
            </Row>
            <Row label="Far download">
              <SliderValue
                label="Far download"
                w={150}
                value={Number(shown("far_kbps"))}
                min={16}
                max={8000}
                step={1}
                show={`${Number(shown("far_kbps"))} kb/s`}
                onChange={(v) => setFar("far_kbps", String(v))}
              />
            </Row>
            <Row label="Far memory">
              <SliderValue
                label="Far memory"
                w={150}
                value={Number(shown("far_mb"))}
                min={1}
                max={256}
                step={1}
                show={`${Number(shown("far_mb"))} MB`}
                onChange={(v) => setFar("far_mb", String(v))}
              />
            </Row>
            <Row label="Textures">
              <SegmentedControl
                size="xs"
                aria-label="Textures"
                value={shown("tex")}
                data={["128", "256", "512", "1024"].map((t) => ({ value: t, label: t }))}
                onChange={(v) => setFar("tex", v)}
              />
            </Row>
            <Button variant="default" mt="sm" onClick={() => edit((d) => ({ ...d, far: [] }))}>
              Reset to preset
            </Button>
          </Card>
        </Stack>
      </SimpleGrid>

      <OtherFar draft={draft} edit={edit} />
    </Stack>
  );
}

/** The far settings the controls above do not show: any key, any value, as typed. */
function OtherFar({ draft, edit }: { draft: Draft; edit: (change: (d: Draft) => Draft) => void }) {
  const listed = draft.far.map((_, i) => i).filter((i) => farListed(draft.far, i));
  // A new row is a key with no control, so it stays in this list until it is typed.
  const freeKey = FAR_KEYS.find((k) => !FAR_CONTROLS.includes(k)) ?? FAR_KEYS[0] ?? "far";
  const bad = listed.some((i) => !settingsFarValueOk(draft.far[i]?.[1] ?? ""));
  return (
    <Card
      title="Other far settings"
      aside={bad ? <Text size="xs" c="ember">A value needs fixing before Save</Text> : undefined}
    >
      <Stack gap="xs">
        {listed.length === 0 && (
          <Text size="sm" c="dimmed">
            None. Settings the controls above do not show are kept here as typed.
          </Text>
        )}
        {listed.map((i) => (
          <Group key={i} wrap="nowrap" align="flex-start">
            <NativeSelect
              aria-label="Setting"
              value={draft.far[i]?.[0] ?? ""}
              data={FAR_KEYS}
              onChange={(e) => {
                const next = e.currentTarget.value;
                edit((d) => ({ ...d, far: d.far.map((row, j) => (j === i ? [next, row[1]] : row)) }));
              }}
            />
            <TextInput
              aria-label="Value"
              value={draft.far[i]?.[1] ?? ""}
              error={settingsFarValueOk(draft.far[i]?.[1] ?? "") ? undefined : "1 to 16 letters, digits or dots"}
              onChange={(e) => {
                const next = e.currentTarget.value;
                edit((d) => ({ ...d, far: d.far.map((row, j) => (j === i ? [row[0], next] : row)) }));
              }}
            />
            <Button variant="default" onClick={() => edit((d) => ({ ...d, far: d.far.filter((_, j) => j !== i) }))}>
              Remove
            </Button>
          </Group>
        ))}
        <div>
          <Button variant="default" onClick={() => edit((d) => ({ ...d, far: [...d.far, [freeKey, "1"]] }))}>
            Add a setting
          </Button>
        </div>
      </Stack>
    </Card>
  );
}
