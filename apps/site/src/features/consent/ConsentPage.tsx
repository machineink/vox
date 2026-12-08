// /consent: a third-party app asks to sign in as you (ADR 0015). Shows who is asking, from which
// host, and what it may do, and sends the answer to the directory, which gives the address to
// send the browser to: back to the app with its code, or with "access denied".

import { Alert, Anchor, Button, Container, Group, List, Loader, Paper, Stack, Text, Title } from "@mantine/core";
import { useState, type ReactNode } from "react";
import { api, messageOf, post } from "../../api/client";
import { useApi, useLoad } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { scopeSays } from "../apps/apps";
import { authorizeQuery } from "../oauth/authorize";
import { safeRedirect, type Asking } from "./consent";

export function ConsentPage() {
  const [query] = useState(() => authorizeQuery(location.search));
  const me = useApi<Me>("/api/me");
  const signedIn = Boolean(me.data?.name);
  const asking = useLoad<Asking | undefined>(
    () => (signedIn && query ? api<Asking>(`/api/oauth/consent?${query}`) : Promise.resolve(undefined)),
    [signedIn, query],
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  async function answer(allow: boolean) {
    if (!query) return;
    setBusy(true);
    setError(undefined);
    try {
      const r = await post<{ redirect?: unknown }>("/api/oauth/consent", { query, allow });
      const to = safeRedirect(r.redirect);
      if (!to) throw new Error("the directory sent an address this page won't follow");
      location.replace(to);
    } catch (e) {
      setError(messageOf(e));
      setBusy(false);
    }
  }

  if (!query) {
    return (
      <Frame>
        <Text c="moon.5">This sign-in link is broken. Start signing in again from the app.</Text>
      </Frame>
    );
  }
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (!signedIn) {
    return (
      <Frame>
        <Text>
          <Anchor href={`/oauth?${query}`}>Sign in</Anchor> to Vox first.
        </Text>
      </Frame>
    );
  }
  if (asking.error) return <Frame><Problem error={asking.error} /></Frame>;
  const app = asking.data;
  if (!app) return <Frame><Loader mx="auto" display="block" /></Frame>;
  return (
    <Frame>
      <Stack gap="md">
        <Text>
          <b>{app.name}</b> wants to sign in with your Vox account.
        </Text>
        <Text size="sm" c="moon.5">
          Anyone can pick any name. This app's details come from <b>{app.host}</b>
          {app.client_uri ? <> ({app.client_uri})</> : null}; if you don't know that address, say no.
        </Text>
        <div>
          <Text size="sm" fw={600}>
            If you allow it, it can:
          </Text>
          <List size="sm" mt="xs">
            {app.scopes.map((s) => (
              <List.Item key={s}>{scopeSays(s)}</List.Item>
            ))}
          </List>
        </div>
        <Text size="sm" c="moon.5">
          You go back to <b>{app.sends_to}</b>. You can take this back any time on your <Anchor href="/apps">apps page</Anchor>.
        </Text>
        {error && (
          <Alert color="ember" role="alert">
            {error}
          </Alert>
        )}
        <Group>
          <Button loading={busy} onClick={() => void answer(true)}>
            Allow
          </Button>
          <Button variant="default" disabled={busy} onClick={() => void answer(false)}>
            No
          </Button>
        </Group>
      </Stack>
    </Frame>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="xs" component="main" py={{ base: "xl", sm: 80 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        <Title order={2} fz="xl" mb="sm">
          Allow this app?
        </Title>
        {children}
      </Paper>
    </Container>
  );
}
