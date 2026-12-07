// /apps: the apps signed in with your Vox account, what each may do, and signing one out (A9).
// Signing out ends the app's sign-in at once; an access token it already holds passes for at
// most ten minutes more.

import { Alert, Anchor, Button, Container, Group, List, Loader, Paper, Stack, Text, Title } from "@mantine/core";
import { useState, type ReactNode } from "react";
import { api, messageOf, post, when } from "../../api/client";
import { useApi, useLoad } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { scopeSays, type MyApps, type SignedInApp } from "./apps";

export function AppsPage() {
  const me = useApi<Me>("/api/me");
  const signedIn = Boolean(me.data?.name);
  const apps = useLoad<MyApps | undefined>(() => (signedIn ? api<MyApps>("/api/me/apps") : Promise.resolve(undefined)), [signedIn]);

  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (!signedIn) {
    return (
      <Frame>
        <Text>
          <Anchor href="/">Sign in</Anchor> to see the apps signed in with your Vox account.
        </Text>
      </Frame>
    );
  }
  return (
    <Frame>
      <Text c="moon.5" mb="md">
        These apps signed in with your Vox account. Sign one out and it needs you to sign in again.
      </Text>
      {apps.error && <Problem error={apps.error} />}
      {!apps.data && !apps.error && <Loader mx="auto" display="block" />}
      {apps.data && apps.data.apps.length === 0 && <Text>No apps are signed in with your account.</Text>}
      <Stack gap="md">
        {apps.data?.apps.map((a) => <AppRow key={a.client_id} app={a} onGone={() => void apps.reload()} />)}
      </Stack>
    </Frame>
  );
}

function AppRow({ app, onGone }: { app: SignedInApp; onGone: () => void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  async function signOut() {
    setBusy(true);
    setError(undefined);
    try {
      await post("/api/me/apps/sign-out", { client_id: app.client_id });
      onGone();
    } catch (e) {
      setError(messageOf(e));
      setBusy(false);
    }
  }
  return (
    <Paper withBorder p="md">
      <Group justify="space-between" align="flex-start" wrap="nowrap">
        <div>
          <Text fw={600}>{app.name}</Text>
          <Text size="sm" c="moon.5">
            Signed in since {when(app.since)}
          </Text>
          {app.scopes.length > 0 && (
            <List size="sm" mt="xs">
              {app.scopes.map((s) => (
                <List.Item key={s}>{scopeSays(s)}</List.Item>
              ))}
            </List>
          )}
        </div>
        <Button variant="default" size="xs" loading={busy} onClick={() => void signOut()} aria-label={`Sign ${app.name} out`}>
          Sign out
        </Button>
      </Group>
      {error && (
        <Alert color="ember" role="alert" mt="sm">
          {error}
        </Alert>
      )}
    </Paper>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="sm" component="main" py={{ base: "xl", sm: 80 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        <Title order={2} fz="xl" mb="sm">
          Apps signed in as you
        </Title>
        {children}
      </Paper>
    </Container>
  );
}
