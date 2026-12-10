// /i/<token>: an invite link (C5). Says who invites you to what, signs you in or up (with the alpha
// code the link may carry, which SignIn reads from the query), then accepts and takes you there: a
// session straight into its world.

import { Alert, Anchor, Button, Container, Loader, Paper, Stack, Text, Title } from "@mantine/core";
import { useEffect, useState, type ReactNode } from "react";
import { api, messageOf, post, when } from "../../api/client";
import { useApi, useLoad } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { SignIn } from "../home/SignIn";
import { afterAccept, forgetInvite, invitedTo, rememberInvite, tokenFromPath, type Accepted, type InviteLook } from "./invite";

export function InvitePage() {
  const token = tokenFromPath(location.pathname);
  const me = useApi<Me>("/api/me");
  const look = useLoad<InviteLook | undefined>(() => (token ? api<InviteLook>(`/api/invites/${token}`) : Promise.resolve(undefined)), [token]);
  const signedIn = !!me.data?.name;
  // signing in with Steam or Discord leaves this tab and comes back to "/", which comes back here
  useEffect(() => {
    if (token && me.data && !signedIn) rememberInvite(token);
  }, [token, me.data, signedIn]);

  if (!token) return <Frame><Text>That invite link isn't complete. Ask whoever sent it for it again.</Text></Frame>;
  if (look.error) return <Frame><Problem error={look.error} /><Anchor href="/">Go to the start</Anchor></Frame>;
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!look.data || !me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  const l = look.data;
  return (
    <Frame>
      <Stack gap="md">
        <Text fz="lg">
          <b>{l.inviter ?? "Someone"}</b> invites you to join {invitedTo(l)}.
        </Text>
        <Text fz="sm" c="moon.5">The link works until {when(l.expires)}.</Text>
        {signedIn ? (
          <Accept token={token} look={l} me={me.data} />
        ) : (
          <>
            <Text fz="sm">Sign in, or make an account, to accept.</Text>
            <SignIn offered={me.data.sign_in_with ?? []} through={me.data.sign_in_through} alphaGate={me.data.alpha_gate} ageGate={me.data.age_gate} onDone={() => void me.reload()} />
          </>
        )}
      </Stack>
    </Frame>
  );
}

function Accept({ token, look, me }: { token: string; look: InviteLook; me: Me }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  // a world is played with a character: make one first, then the start page brings you back
  if (look.kind === "session" && !me.character) {
    return (
      <Stack gap="xs">
        <Text fz="sm">You need a character to play.</Text>
        <div>
          <Button component="a" href="/create" onClick={() => rememberInvite(token)}>Make your character</Button>
        </div>
      </Stack>
    );
  }
  async function accept() {
    setBusy(true);
    setError(undefined);
    try {
      const r = await post<Accepted>(`/api/invites/${token}/accept`);
      forgetInvite();
      location.assign(afterAccept(r));
    } catch (e) {
      setError(messageOf(e));
      setBusy(false);
    }
  }
  return (
    <Stack gap="xs">
      <div>
        <Button size="md" loading={busy} onClick={() => void accept()}>
          {look.kind === "session" ? "Join them" : "Accept"}
        </Button>
      </div>
      <Text fz="sm" c="moon.5">Signed in as {me.name}.</Text>
      {error && <Alert color="ember" role="alert">{error}</Alert>}
    </Stack>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="sm" component="main" py={{ base: "xl", sm: 60 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        <Title order={2} fz="xl" mb="md">An invite</Title>
        {children}
      </Paper>
    </Container>
  );
}
