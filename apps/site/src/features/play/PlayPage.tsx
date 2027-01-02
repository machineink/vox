// Playing in the browser: get a sign-in token, then start the WebAssembly client (game/wasm.ts)
// on the canvas. It reports how it's getting on through window.vox_status, vox_ready and
// vox_error.

import { Anchor, Center, Progress, Stack, Text, Transition } from "@mantine/core";
import { useEffect, useRef, useState } from "react";
import { api, messageOf, post, worldUrl } from "../../api/client";
import type { Me, Token } from "../../api/types";
import { Problem } from "../../components/Problem";
import { Wordmark } from "../../components/Wordmark";
import { farFromSearch, loadClient, webgpuProblem } from "../../game/wasm";
import { setPageContext } from "../../report/context";
import { sessionFromSearch } from "../invite/invite";

/** A session's way in (`POST /api/sessions/{urn}/join`). */
interface SessionJoin {
  url: string;
  ticket: string;
}

const STAGES = 5;
// how long the client may take from starting to showing the world before we say it didn't
const START_LIMIT_MS = 60_000;

export function PlayPage() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [stage, setStage] = useState(0);
  const [status, setStatus] = useState("Opening Limbo…");
  const [error, setError] = useState<string>();
  const [ready, setReady] = useState(false);
  const [keys, setKeys] = useState(false);

  useEffect(() => {
    const step = (text: string) => {
      setStage((s) => Math.min(s + 1, STAGES));
      setStatus(text);
    };
    window.vox_status = step;
    let shown = false;
    let watchdog: ReturnType<typeof setTimeout> | undefined;
    window.vox_ready = () => {
      shown = true;
      clearTimeout(watchdog);
      setStage(STAGES);
      setReady(true);
      setKeys(true);
      canvas.current?.focus();
      setTimeout(() => setKeys(false), 12000);
    };
    window.vox_error = (text) => setError(text);

    (async () => {
      const me = await api<Me>("/api/me");
      if (!me.name) return void (location.href = "/");
      if (!me.character) return void (location.href = "/create");
      step("Signing you in…");
      const t = await post<Token>("/api/token");
      // a session (C4, C5: ?session=<urn>) is joined with a ticket, asked for once the client has
      // loaded, since a ticket lasts a minute; any other world with the sign-in token
      const session = sessionFromSearch(location.search);
      const want = new URLSearchParams(location.search).get("world");
      const world = session ? { id: "", name: "the session", url: "" } : (t.worlds.find((w) => w.name === want) ?? t.worlds[0]);
      if (!world) throw new Error("there are no worlds to go to yet");
      document.title = `${session ? "A session" : world.name} · Vox`;
      setPageContext({ world: session ?? (world.id ? `${world.name} (${world.id})` : world.name) });
      // before megabytes of client: can this browser draw it at all?
      const why = await webgpuProblem();
      if (why) throw new Error(why);
      step("Loading the client…");
      const start = await loadClient();
      step(`Going to ${world.name}…`);
      const way = session ? await post<SessionJoin>(`/api/sessions/${session}/join`) : { url: world.url, ticket: t.token };
      start({
        canvas: "#game",
        url: worldUrl(way.url),
        token: way.ticket,
        name: t.name,
        model: t.character.model,
        wear: t.character.wear,
        far: farFromSearch(location.search),
      });
      watchdog = setTimeout(() => {
        if (!shown) setError("The game didn't start in this browser. Reload to try again, or play in Chrome or Edge.");
      }, START_LIMIT_MS);
    })().catch((err) => setError(messageOf(err)));

    return () => {
      clearTimeout(watchdog);
      delete window.vox_status;
      delete window.vox_ready;
      delete window.vox_error;
    };
  }, []);

  return (
    <>
      <canvas id="game" ref={canvas} className="vox-game" tabIndex={0} aria-label="The world" />
      <Transition mounted={!ready || !!error} transition="fade" duration={400}>
        {(style) => (
          <Center pos="fixed" inset={0} bg="#070d1c" style={style} aria-live="polite">
            <Stack align="center" gap="md" w="min(360px, 80vw)">
              <Wordmark />
              <Progress value={(stage / STAGES) * 100} w="100%" size="sm" transitionDuration={300} />
              <Text c="moon.5">{status}</Text>
              {error && (
                <>
                  <Problem error={error} />
                  <Anchor href="/">Back to the start</Anchor>
                </>
              )}
            </Stack>
          </Center>
        )}
      </Transition>
      <Transition mounted={keys} transition="slide-up">
        {(style) => (
          <Text
            pos="fixed"
            bottom={12}
            left="50%"
            fz="sm"
            c="moon.5"
            px="md"
            py={6}
            bg="rgba(8,13,28,0.85)"
            style={{ ...style, transform: "translateX(-50%)", borderRadius: 999, whiteSpace: "nowrap" }}
          >
            Click to look · WASD to walk · left click breaks, right click places · E for blocks · hold Tab to quick-select · Esc for the menu · a controller works too
          </Text>
        )}
      </Transition>
    </>
  );
}
