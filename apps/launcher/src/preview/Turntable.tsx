// The turntable in React: starts the 3D view once (three.js is loaded only now, so the rest of the
// launcher starts without it), shows each new pick, and puts the portrait (`fallback`) in its place
// when there is no WebGL or a file cannot be had. It never throws into the page.

import { Box, Center, Loader } from "@mantine/core";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { catalogueFile } from "../api";
import { cleanBare, cleanFits, cleanShapes, type Worn } from "./placement";
import type { Preview } from "./Preview";

/** What the view shows: still starting, drawing, or given up for the portrait. */
export type ViewState = "loading" | "ready" | "flat";

/** The three fit tables, read through Rust; a table that cannot be read is empty (the defaults). */
async function tables() {
  const [fits, bare, shapes] = await Promise.all(
    ["data/head_fit.json", "data/bare_heads.json", "data/body_fit.json"].map((path) =>
      catalogueFile(path)
        .then((b) => JSON.parse(new TextDecoder().decode(b)) as unknown)
        .catch(() => ({})),
    ),
  );
  return { fits: cleanFits(fits), bare: cleanBare(bare), shapes: cleanShapes(shapes) };
}

interface Props {
  /** The character's model path (`models/cat.glb`). */
  model: string;
  worn: Worn[];
  size: { w: number; h: number };
  /** Shown instead of the 3D view when it cannot run. */
  fallback: ReactNode;
}

export function Turntable({ model, worn, size, fallback }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [view, setView] = useState<Preview | null>(null);
  const [state, setState] = useState<ViewState>("loading");

  useEffect(() => {
    let alive = true;
    let made: Preview | undefined;
    (async () => {
      try {
        const [{ Preview }, t] = await Promise.all([import("./Preview"), tables()]);
        if (!alive || !canvas.current) return;
        made = new Preview(canvas.current, t.fits, t.bare, t.shapes);
        setView(made);
      } catch (err) {
        console.warn("no 3D preview:", err);
        if (alive) setState("flat");
      }
    })();
    return () => {
      alive = false;
      made?.dispose();
    };
  }, []);

  // `worn` is a new array each render, so the key is what it holds
  const wornKey = worn.map((w) => `${w.slot}:${w.id}`).join();
  useEffect(() => {
    if (!view) return;
    let alive = true;
    view
      .show(model, worn)
      .then(() => alive && setState("ready"))
      .catch((err: unknown) => {
        console.warn("no 3D preview of", model, err);
        if (alive) setState("flat");
      });
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, model, wornKey]);

  return (
    <Box pos="relative" w={size.w} h={size.h} aria-label="Your character, turning">
      <canvas
        ref={canvas}
        style={{ width: "100%", height: "100%", display: state === "flat" ? "none" : "block", borderRadius: 8 }}
      />
      {state === "loading" && (
        <Center pos="absolute" inset={0}>
          <Loader size="sm" />
        </Center>
      )}
      {state === "flat" && <Center h="100%">{fallback}</Center>}
    </Box>
  );
}
