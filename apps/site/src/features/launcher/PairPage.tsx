// The page a player opens on their phone to sign in a launcher that shows a code (SteamOS's Game
// Mode, where the launcher can't use a browser on its own screen). The code comes from the
// launcher's QR code (/pair?code=...) or is typed. Signed in, the page names the waiting device and
// asks; nothing signs the launcher in until Allow is pressed.

import { Alert, Button, Container, Group, Loader, Paper, Stack, Text, TextInput, Title } from "@mantine/core";
import { useEffect, useState, type ReactNode } from "react";
import { messageOf, post } from "../../api/client";
import { useApi } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { SignIn } from "../home/SignIn";
import { normalCode, shownCode } from "./pair";

type Step = { kind: "enter" } | { kind: "ask"; code: string; device: string } | { kind: "done"; allowed: boolean };

export function PairPage() {
  const me = useApi<Me>("/api/me");
  const [typed, setTyped] = useState(() => new URLSearchParams(location.search).get("code") ?? "");
  const [step, setStep] = useState<Step>({ kind: "enter" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const signedIn = Boolean(me.data?.name);

  const look = async (raw: string) => {
    const code = normalCode(raw);
    if (!code) {
      setError("A code is 8 letters, like BCDF-GHJK.");
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      const found = await post<{ device: string }>("/api/launcher/pair/look", { user_code: code });
      setStep({ kind: "ask", code, device: found.device });
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  // a code from the QR code is looked up once signed in; Allow is still the player's to press
  useEffect(() => {
    if (signedIn && step.kind === "enter" && normalCode(typed)) void look(typed);
    // only when the sign-in state arrives
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [signedIn]);

  const answer = async (code: string, allow: boolean) => {
    setBusy(true);
    setError(undefined);
    try {
      await post("/api/launcher/pair/approve", { user_code: code, allow });
      setStep({ kind: "done", allowed: allow });
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  if (me.loading && !me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;

  if (!signedIn) {
    return (
      <Frame>
        <Title order={2} fz="xl">
          Sign in to allow the Vox launcher
        </Title>
        <Text c="moon.5" mb="md">
          Sign in here, then this page asks you to allow the launcher that shows the code.
        </Text>
        <SignIn offered={me.data?.sign_in_with ?? []} through={me.data?.sign_in_through} alphaGate={me.data?.alpha_gate} ageGate={me.data?.age_gate} onDone={() => void me.reload()} />
      </Frame>
    );
  }

  if (step.kind === "done") {
    return (
      <Frame>
        <Text>
          {step.allowed
            ? "Allowed. The launcher signs itself in within a few seconds. You can close this page."
            : "Refused. The launcher is not signed in. You can close this page."}
        </Text>
      </Frame>
    );
  }

  const problem = error && (
    <Alert color="ember" role="alert">
      {error}
    </Alert>
  );

  if (step.kind === "ask") {
    return (
      <Frame>
        <Stack gap="lg">
          <Title order={2} fz="xl">
            Sign in the Vox launcher on {step.device} as {me.data?.name}?
          </Title>
          <Text c="moon.6">
            The launcher shows the code {shownCode(step.code)}. Only allow this if that code is on your own screen
            right now. If someone sent you this code or link, press Refuse.
          </Text>
          <Group gap="sm" grow>
            <Button type="button" size="md" loading={busy} onClick={() => void answer(step.code, true)}>
              Allow
            </Button>
            <Button type="button" size="md" variant="default" disabled={busy} onClick={() => void answer(step.code, false)}>
              Refuse
            </Button>
          </Group>
          {problem}
        </Stack>
      </Frame>
    );
  }

  return (
    <Frame>
      <Stack gap="md" component="form" onSubmit={(e) => {
          e.preventDefault();
          void look(typed);
        }}>
        <Title order={2} fz="xl">
          Sign in a Vox launcher
        </Title>
        <Text c="moon.6">Type the code the launcher shows.</Text>
        <TextInput label="Code" placeholder="BCDF-GHJK" value={typed} autoCapitalize="characters" autoComplete="off" onChange={(e) => setTyped(e.currentTarget.value)} />
        <Button type="submit" loading={busy}>
          Next
        </Button>
        {problem}
      </Stack>
    </Frame>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="xs" component="main" py={{ base: "xl", sm: 80 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        {children}
      </Paper>
    </Container>
  );
}
