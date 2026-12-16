// The generator preview: a top-down picture of the world as its generator makes it, with the templates
// saved so far (the host's `/w/<id>/preview.png`). It is drawn when asked, not on every edit, because
// making one is a whole generator run. A world with no generator answers 404, and the panel says so.

import { Alert, Button, Image, Stack, Text } from "@mantine/core";
import { useEffect, useState } from "react";

/** the picture's address: coarser for a bigger step, and `nonce` makes a new one after a template is saved */
export function previewUrl(world: string, step: number, nonce: number): string {
  return `/w/${encodeURIComponent(world)}/preview.png?step=${Math.trunc(step)}&n=${nonce}`;
}

/** what the page says for the host's answer to a picture */
export function previewProblem(status: number): string {
  if (status === 404) return "This world has no generator to draw.";
  if (status === 429) return "A picture is being made. Try again in a moment.";
  return `The picture could not be made (${status}).`;
}

export function GeneratorPreview({ world }: { world: string }) {
  const [nonce, setNonce] = useState(0);
  const [src, setSrc] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const [busy, setBusy] = useState(false);
  // a new world has no picture of the last one
  useEffect(() => {
    setSrc(undefined);
    setProblem(undefined);
  }, [world]);
  const draw = async () => {
    setBusy(true);
    setProblem(undefined);
    try {
      const r = await fetch(previewUrl(world, 4, nonce + 1));
      setNonce(nonce + 1);
      if (!r.ok) {
        setSrc(undefined);
        setProblem(previewProblem(r.status));
        return;
      }
      const url = URL.createObjectURL(await r.blob());
      setSrc((old) => {
        if (old) URL.revokeObjectURL(old);
        return url;
      });
    } catch {
      setProblem("The picture could not be fetched.");
    } finally {
      setBusy(false);
    }
  };
  return (
    <Stack gap="xs" aria-label="Generator preview">
      <Text fz="sm" fw={600}>
        Generator preview
      </Text>
      <Button size="xs" variant="light" loading={busy} onClick={draw}>
        {src ? "Draw again" : "Draw the generator's world"}
      </Button>
      {problem && <Alert color="yellow">{problem}</Alert>}
      {src && <Image src={src} alt="The world as its generator makes it, from above" style={{ imageRendering: "pixelated" }} />}
    </Stack>
  );
}
