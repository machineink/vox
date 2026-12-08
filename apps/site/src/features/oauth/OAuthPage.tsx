// The page an app's sign-in comes to when the browser isn't signed in (ADR 0015). Signed in, it
// sends the browser straight back to the directory, which gives the app its code. Apps here are
// Machine Ink's own, registered by the operators, so no consent step; a third-party app's first
// sign-in goes to /consent from the directory.

import { Container, Loader, Paper, Text, Title } from "@mantine/core";
import { useEffect, useState, type ReactNode } from "react";
import { useApi } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { SignIn } from "../home/SignIn";
import { authorizeQuery, authorizeUrl, forgetQuery, rememberQuery } from "./authorize";

export function OAuthPage() {
  const [query] = useState(() => authorizeQuery(location.search));
  const me = useApi<Me>("/api/me");

  useEffect(() => {
    if (!query || !me.data) return;
    if (me.data.name) {
      forgetQuery();
      location.replace(authorizeUrl(query));
    } else {
      // Steam and Discord sign-in come back to "/", which follows the kept query here
      rememberQuery(location.search);
    }
  }, [query, me.data]);

  if (!query) {
    return (
      <Frame>
        <Title order={2} fz="xl">
          This sign-in link is broken
        </Title>
        <Text c="moon.5">Start signing in again from the app.</Text>
      </Frame>
    );
  }
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!me.data || me.data.name) return <Frame><Loader mx="auto" display="block" /></Frame>;

  return (
    <Frame>
      <Title order={2} fz="xl">
        Sign in to Vox
      </Title>
      <Text c="moon.5" mb="md">
        Sign in with your Vox account, then you go straight back to the app.
      </Text>
      <SignIn offered={me.data.sign_in_with ?? []} alphaGate={me.data.alpha_gate} ageGate={me.data.age_gate} onDone={() => void me.reload()} />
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
