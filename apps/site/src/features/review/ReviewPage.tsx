// /review: the moderators' queue (ADR 0014, C6). Releases waiting in review, and those held, each
// with the review agent's findings; a moderator sends one live or holds it, and says why. The
// content manager reads that reason. Everything here is checked again by the directory.

import { Alert, Badge, Button, Container, Group, Loader, Paper, SegmentedControl, Stack, Text, Textarea, Title } from "@mantine/core";
import { useState, type ReactNode } from "react";
import { api, messageOf, post, when } from "../../api/client";
import { useApi, useLoad } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { inOrder, mayModerate, reasonOk, sure, type QueuedRelease } from "./review";

export function ReviewPage() {
  const me = useApi<Me & { site_roles?: string[] }>("/api/me");
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (!mayModerate(me.data.site_roles)) return <Frame><Text>The review queue is for moderators.</Text></Frame>;
  return <Queue />;
}

function Queue() {
  const [state, setState] = useState<"in_review" | "held">("in_review");
  const list = useLoad<{ releases: QueuedRelease[] }>(() => api(`/api/admin/releases?state=${state}`), [state]);
  return (
    <Frame>
      <SegmentedControl
        mb="md"
        value={state}
        onChange={(v) => setState(v as "in_review" | "held")}
        data={[{ value: "in_review", label: "In review" }, { value: "held", label: "Held" }]}
      />
      {list.error && <Problem error={list.error} />}
      {list.data && list.data.releases.length === 0 && <Text c="dimmed">Nothing is waiting.</Text>}
      <Stack gap="md">
        {list.data && inOrder(list.data.releases).map((r) => <Item key={r.urn} r={r} onDone={() => void list.reload()} />)}
      </Stack>
    </Frame>
  );
}

function Item({ r, onDone }: { r: QueuedRelease; onDone: () => void }) {
  const [reason, setReason] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  async function decide(live: boolean) {
    setError(undefined);
    setBusy(true);
    try {
      await post("/api/admin/releases/review", { release: r.urn, live, reason: reason.trim() });
      onDone();
    } catch (e) {
      setError(messageOf(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Paper withBorder p="md">
      <Group justify="space-between" mb="xs">
        <Text fw={600}>Release {r.number}</Text>
        <Group gap="xs">
          <Badge variant="light">{r.rating.replace("_plus", "+")}</Badge>
          {r.review && <Badge color={r.review.route === "clean" ? "green" : r.review.route === "flagged" ? "yellow" : "ember"}>{r.review.route}</Badge>}
        </Group>
      </Group>
      <Text fz="xs" c="dimmed" mb="xs" style={{ wordBreak: "break-all" }}>
        {r.listing} · content {r.content} · submitted {when(r.created)}
      </Text>
      {r.descriptors.length > 0 && <Text fz="sm" mb="xs">Descriptors: {r.descriptors.join(", ")}</Text>}
      {r.packs.length > 0 && <Text fz="sm" mb="xs">Packs: {r.packs.length}</Text>}
      {r.review ? (
        <Stack gap={4} mb="sm">
          <Text fz="sm" fw={500}>Review agent ({r.review.checklist})</Text>
          {r.review.findings.length === 0 && <Text fz="sm" c="dimmed">No findings.</Text>}
          {r.review.findings.map((f, i) => (
            <Text key={i} fz="sm">
              <b>{f.rule}</b>: {f.says} ({sure(f.confidence)}){f.evidence && f.evidence.length > 0 ? ` · ${f.evidence.map((e) => `${e.kind} ${e.at}`).join("; ")}` : ""}
            </Text>
          ))}
        </Stack>
      ) : (
        <Text fz="sm" c="dimmed" mb="sm">Not reviewed by the agent yet.</Text>
      )}
      {r.decision && <Text fz="sm" mb="sm">Last decision: {r.decision.decision}, "{r.decision.reason}"</Text>}
      {error && <Alert color="ember" role="alert" mb="sm">{error}</Alert>}
      <Textarea
        label="Reason (the content manager reads it)"
        value={reason}
        onChange={(e) => setReason(e.currentTarget.value)}
        autosize
        minRows={2}
        maxLength={1000}
        mb="sm"
      />
      <Group>
        <Button size="xs" disabled={busy || !reasonOk(reason)} onClick={() => void decide(true)}>Send live</Button>
        {r.state !== "held" && (
          <Button size="xs" variant="default" disabled={busy || !reasonOk(reason)} onClick={() => void decide(false)}>Hold</Button>
        )}
      </Group>
    </Paper>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="md" component="main" py={{ base: "xl", sm: 60 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        <Title order={2} fz="xl" mb="md">Review queue</Title>
        {children}
      </Paper>
    </Container>
  );
}
