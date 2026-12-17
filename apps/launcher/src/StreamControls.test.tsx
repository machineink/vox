// The Stream page's camera rows: the name per system, and the one-time command when the Linux
// camera is missing.

import { describe, expect, test } from "bun:test";
import { MantineProvider } from "@mantine/core";
import { renderToStaticMarkup } from "react-dom/server";
import type { AvatarSettings, StreamCamera } from "./api";
import { StreamControls } from "./StreamControls";
import { theme } from "./theme";

const settings: AvatarSettings = { found: true, values: {}, vowels: false, running: false };

function page(camera: StreamCamera | null): string {
  return renderToStaticMarkup(
    <MantineProvider theme={theme}>
      <StreamControls s={settings} save={async () => true} camera={camera} />
    </MantineProvider>,
  );
}

describe("the camera on the Stream page", () => {
  test("a missing Linux camera shows its command in plain words", () => {
    const html = page({
      name: "Vox Stream",
      ready: false,
      note: "There is no Vox Stream camera yet. Install the v4l2loopback package, then run this once:",
      command: 'sudo modprobe v4l2loopback exclusive_caps=1 card_label="Vox Stream"',
    });
    expect(html).toContain("No camera yet");
    expect(html).toContain("exclusive_caps=1");
    expect(html).toContain("Vox Stream");
  });

  test("a ready camera shows its name and no warning", () => {
    const html = page({ name: "Vox Stream", ready: true, note: "Ready. Apps list a camera called Vox Stream.", command: null });
    expect(html).not.toContain("No camera yet");
    expect(html).toContain("Vox Stream");
  });

  test("Windows keeps OBS's name", () => {
    const html = page({ name: "OBS Virtual Camera", ready: true, note: "x", command: null });
    expect(html).toContain("OBS Virtual Camera");
  });
});
