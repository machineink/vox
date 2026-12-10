// Making an invite link (C5) for a workspace, a crew or a session: how many may use it and for how
// long, then the link (shown once: only its hash is kept) with a copy button and its QR code.

import { Alert, Button, CopyButton, Group, NumberInput, Stack, Text, TextInput } from "@mantine/core";
import { useState } from "react";
import { messageOf, post, when } from "../api/client";
import { Qr } from "./Qr";

interface Made {
  link: string;
  uses: number;
  expires: number;
}

export function InviteLink({ kind, target, what }: { kind: "workspace" | "crew" | "session"; target: string; what: string }) {
  const [uses, setUses] = useState<number>(kind === "session" ? 4 : 1);
  const [days, setDays] = useState<number>(7);
  const [made, setMade] = useState<Made>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  async function make() {
    setBusy(true);
    setError(undefined);
    try {
      setMade(await post<Made>("/api/invites", { kind, target, uses, days }));
    } catch (e) {
      setError(messageOf(e));
    } finally {
      setBusy(false);
    }
  }
  if (made) {
    const url = `${location.origin}${made.link}`;
    return (
      <Stack gap="xs">
        <Text fz="sm">
          Anyone with this link can join {what}, {made.uses === 1 ? "once" : `${made.uses} people`}, until {when(made.expires)}. It is shown only now.
        </Text>
        <Group gap="xs" wrap="nowrap">
          <TextInput value={url} readOnly aria-label="The invite link" style={{ flex: 1 }} onFocus={(e) => e.currentTarget.select()} />
          <CopyButton value={url}>{({ copied, copy }) => <Button variant="default" onClick={copy}>{copied ? "Copied" : "Copy"}</Button>}</CopyButton>
        </Group>
        <Qr text={url} label={`A QR code of the invite link to ${what}`} />
        <div>
          <Button size="xs" variant="subtle" onClick={() => setMade(undefined)}>Make another</Button>
        </div>
      </Stack>
    );
  }
  return (
    <Stack gap="xs">
      <Group gap="xs" align="flex-end">
        <NumberInput label="People" min={1} max={100} value={uses} onChange={(v) => setUses(Number(v) || 1)} w={96} />
        <NumberInput label="Days" min={1} max={30} value={days} onChange={(v) => setDays(Number(v) || 1)} w={96} />
        <Button variant="default" loading={busy} onClick={() => void make()}>Make an invite link</Button>
      </Group>
      {error && <Alert color="ember" role="alert">{error}</Alert>}
    </Stack>
  );
}
