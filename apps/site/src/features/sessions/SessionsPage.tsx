// /sessions: the sessions you may join (yours first, each of yours with an invite link) and the
// worlds you may launch one of. A session is a private copy of a released world (vox.directory C4),
// played at /play?session=<urn>.

import { Alert, Anchor, Badge, Button, Card, Container, Group, Loader, Paper, SegmentedControl, Stack, Text, Title } from "@mantine/core";
import { useState, type ReactNode } from "react";
import { api, messageOf, post } from "../../api/client";
import { useApi, useLoad } from "../../api/hooks";
import type { Me } from "../../api/types";
import { InviteLink } from "../../components/InviteLink";
import { Problem } from "../../components/Problem";
import { launchable, minutesLeft, whoJoins, type Release, type Session, type WorldListing } from "./sessions";

export function SessionsPage() {
  const me = useApi<Me>("/api/me");
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (!me.data.name) return <Frame><Text><Anchor href="/">Sign in</Anchor> to play sessions.</Text></Frame>;
  return <Frame><Sessions /></Frame>;
}

function Sessions() {
  const sessions = useLoad<{ sessions: Session[] }>(() => api("/api/sessions"), []);
  const worlds = useLoad<{ listings: WorldListing[] }>(() => api("/api/listings?kind=world"), []);
  return (
    <Stack gap="xl">
      <Stack gap="sm">
        <Title order={3} fz="lg">Sessions you can join</Title>
        {sessions.error && <Problem error={sessions.error} />}
        {!sessions.data && !sessions.error && <Loader size="sm" />}
        {sessions.data?.sessions.length === 0 && <Text c="moon.5" fz="sm">None right now. Launch one below, or ask a friend for an invite.</Text>}
        {sessions.data?.sessions.map((s) => <SessionCard key={s.urn} s={s} />)}
      </Stack>
      <Stack gap="sm">
        <Title order={3} fz="lg">Worlds to launch</Title>
        {worlds.error && <Problem error={worlds.error} />}
        {!worlds.data && !worlds.error && <Loader size="sm" />}
        {worlds.data?.listings.length === 0 && <Text c="moon.5" fz="sm">No released worlds yet.</Text>}
        {worlds.data?.listings.map((l) => <WorldCard key={l.urn} l={l} onLaunched={() => void sessions.reload()} />)}
      </Stack>
    </Stack>
  );
}

function SessionCard({ s }: { s: Session }) {
  return (
    <Card withBorder radius="md" bg="rgba(255,255,255,0.04)">
      <Stack gap="xs">
        <Group justify="space-between" wrap="nowrap">
          <div>
            <Text fw={700}>{s.title ?? "A world"}</Text>
            <Text fz="xs" c="moon.5">
              {s.mine ? "Yours" : `${s.owner ?? "Someone"}'s`}, for {whoJoins(s)}; up to {s.capacity} players, {minutesLeft(s.ends)} minutes left
            </Text>
          </div>
          <Button component="a" href={`/play?session=${encodeURIComponent(s.urn)}`}>Join</Button>
        </Group>
        {s.mine && <InviteLink kind="session" target={s.urn} what={s.title ?? "your session"} />}
      </Stack>
    </Card>
  );
}

function WorldCard({ l, onLaunched }: { l: WorldListing; onLaunched: () => void }) {
  const [visibility, setVisibility] = useState("invite");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  async function launch() {
    setBusy(true);
    setError(undefined);
    try {
      const { releases } = await api<{ releases: Release[] }>(`/api/listings/${l.urn}/releases`);
      const r = launchable(releases);
      if (!r) throw new Error("this world has no live release to play yet");
      await post("/api/sessions", { release: r.urn, visibility });
      onLaunched();
    } catch (e) {
      setError(messageOf(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <Card withBorder radius="md" bg="rgba(255,255,255,0.04)">
      <Stack gap="xs">
        <Group gap="xs">
          <Text fw={700}>{l.title}</Text>
          <Badge variant="light" color="gray" tt="none">{l.rating}</Badge>
        </Group>
        {l.summary && <Text fz="sm">{l.summary}</Text>}
        <Group gap="xs">
          <SegmentedControl size="xs" value={visibility} onChange={setVisibility} data={[{ value: "invite", label: "Invite only" }, { value: "friends", label: "Friends" }]} aria-label="Who may join" />
          <Button size="xs" variant="default" loading={busy} onClick={() => void launch()}>Launch a session</Button>
        </Group>
        {error && <Alert color="ember" role="alert">{error}</Alert>}
      </Stack>
    </Card>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="sm" component="main" py={{ base: "xl", sm: 60 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        <Title order={2} fz="xl" mb="md">Sessions</Title>
        {children}
      </Paper>
    </Container>
  );
}
