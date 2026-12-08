// The page the desktop launcher opens to sign itself in. Signed in, it asks you to allow the
// launcher; Allow asks the directory for a one-time code and sends the browser to the launcher's
// loopback address with it. Nothing is sent until you press Allow.

import { Alert, Button, Container, Group, Loader, Paper, Stack, Text, Title } from "@mantine/core";
import { useEffect, useState, type ReactNode } from "react";
import { messageOf, post } from "../../api/client";
import { useApi } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { SignIn } from "../home/SignIn";
import { forgetLink, needsCharacter, parseLink, redirectUrl, rememberLink } from "./link";

export function LinkPage() {
  // read once: the link is the page's address, and checking it again on each render gains nothing
  const [link] = useState(() => parseLink(location.search));
  const me = useApi<Me>("/api/me");
  const [busy, setBusy] = useState(false);
  const [cancelled, setCancelled] = useState(false);
  const [error, setError] = useState<string>();

  // signed out, keep the link: Steam and Discord sign-in leave this page and bring you back to it
  useEffect(() => {
    if (link && me.data && !me.data.name) rememberLink(location.search);
  }, [link, me.data]);

  // signed in with no character: the directory would refuse the launcher's launch token, so make
  // one first. The link is kept, and the create page comes back to "/", which returns here.
  const characterFirst = Boolean(link && me.data && needsCharacter(me.data));
  useEffect(() => {
    if (!link || !characterFirst) return;
    rememberLink(location.search);
    location.href = "/create";
  }, [link, characterFirst]);

  if (!link) {
    return (
      <Frame>
        <Title order={2} fz="xl">
          This sign-in link is broken
        </Title>
        <Text c="moon.5">Start the sign-in again from the Vox launcher.</Text>
      </Frame>
    );
  }

  if (me.loading && !me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;

  if (characterFirst) {
    return (
      <Frame>
        <Text>Make your character first. This page brings you back to allow the launcher.</Text>
      </Frame>
    );
  }

  if (!me.data?.name) {
    return (
      <Frame>
        <Title order={2} fz="xl">
          Sign in to allow the Vox launcher
        </Title>
        <Text c="moon.5" mb="md">
          Sign in here, then the launcher asks you to allow it.
        </Text>
        <SignIn offered={me.data?.sign_in_with ?? []} through={me.data?.sign_in_through} alphaGate={me.data?.alpha_gate} ageGate={me.data?.age_gate} onDone={() => {
            // signed in on this page: the remembered link is not needed for a return trip
            forgetLink();
            void me.reload();
          }} />
      </Frame>
    );
  }

  if (cancelled) {
    return (
      <Frame>
        <Text>The launcher is not signed in. You can close this tab.</Text>
      </Frame>
    );
  }

  // Allow sends the browser away on success, so the busy state stays until the page is gone
  const allow = async () => {
    forgetLink();
    setBusy(true);
    setError(undefined);
    try {
      const issued = await post<{ code: string }>("/api/launcher/code", { challenge: link.challenge, device: link.device });
      window.location.replace(redirectUrl(link, issued.code));
    } catch (err) {
      setError(messageOf(err));
      setBusy(false);
    }
  };

  return (
    <Frame>
      <Stack gap="lg">
        <Title order={2} fz="xl">
          Sign in the Vox launcher on {link.device} as {me.data.name}?
        </Title>
        <Text c="moon.6">
          Only allow this if you just started signing in from the Vox launcher on your own computer.
          It stays signed in until you remove it under Your launchers.
        </Text>
        <Group gap="sm" grow>
          <Button type="button" size="md" loading={busy} onClick={() => void allow()}>
            Allow
          </Button>
          <Button type="button" size="md" variant="default" disabled={busy} onClick={() => {
              forgetLink();
              setCancelled(true);
            }}>
            Cancel
          </Button>
        </Group>
        {error && (
          <Alert color="ember" role="alert">
            {error}
          </Alert>
        )}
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
