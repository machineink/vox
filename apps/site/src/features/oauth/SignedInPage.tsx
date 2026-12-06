// /signed-in: back from signing in on vox.directory (ADR 0009, through.ts). The code it brings is
// traded here, from this site's own page, for this site's session cookie; then on to the page
// the sign-in started from.

import { Button, Container, Loader, Paper, Text, Title } from "@mantine/core";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Problem } from "../../components/Problem";
import { finishSignIn } from "./through";

const SESSION = "/api/oauth/session";

export function SignedInPage() {
  const [problem, setProblem] = useState<string>();
  // once: the kept sign-in is forgotten as it is read (StrictMode runs effects twice in development)
  const started = useRef(false);

  useEffect(() => {
    if (started.current) return;
    started.current = true;
    const done = finishSignIn(location.search);
    // the code is spent either way: keep it out of the address bar and history
    history.replaceState(null, "", "/signed-in");
    if ("problem" in done) {
      setProblem(done.problem);
      return;
    }
    fetch(SESSION, { method: "POST", credentials: "same-origin", body: done.form })
      .then(async (r) => {
        if (r.status === 204) {
          location.replace(done.back);
          return;
        }
        const said = (await r.json().catch(() => null)) as { error?: string } | null;
        setProblem(said?.error === "temporarily_unavailable" ? "Too many sign-ins. Wait a few minutes, then try again." : "That sign-in didn't work. Try again.");
      })
      .catch(() => setProblem("Vox couldn't be reached. Try again."));
  }, []);

  return (
    <Container size="xs" component="main" py={{ base: "xl", sm: 80 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        {problem ? <Failed problem={problem} /> : <Loader mx="auto" display="block" aria-label="Signing in" />}
      </Paper>
    </Container>
  );
}

function Failed({ problem }: { problem: string }): ReactNode {
  return (
    <>
      <Title order={2} fz="xl" mb="sm">
        Not signed in
      </Title>
      <Problem error={problem} />
      <Text mt="md">
        <Button component="a" href="/" variant="default">
          Back to Vox
        </Button>
      </Text>
    </>
  );
}
