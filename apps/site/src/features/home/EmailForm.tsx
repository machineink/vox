// A verified email (ADR 0011, B2): ask for a code, type it in. Used only for verification,
// recovery and security notices. The directory answers 503 until the operators set up mail.

import { Alert, Button, Group, Stack, Text, TextInput } from "@mantine/core";
import { useState } from "react";
import { api, messageOf, post } from "../../api/client";
import { useLoad } from "../../api/hooks";

interface Held {
  address: string | null;
  verified: boolean;
  waiting_for_code: string | null;
}

/** Six digits, spaces ignored: what the code field accepts. */
export const codeFrom = (typed: string): string | undefined => (/^\d{6}$/.test(typed.replace(/\s+/g, "")) ? typed.replace(/\s+/g, "") : undefined);

export function EmailForm({ onVerified }: { onVerified?: () => void }) {
  const held = useLoad<Held>(() => api("/api/email"), []);
  const [address, setAddress] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  async function run(work: () => Promise<unknown>) {
    setBusy(true);
    setError(undefined);
    try {
      await work();
      await held.reload();
    } catch (e) {
      setError(messageOf(e));
    } finally {
      setBusy(false);
    }
  }

  if (held.error) return null;
  if (!held.data) return null;
  if (held.data.verified) {
    return <Text fz="sm" c="moon.5">Email: {held.data.address} (verified)</Text>;
  }
  return (
    <Stack gap="xs">
      <Text fz="sm" c="moon.5">Add an email to recover your account and get security notices.</Text>
      {held.data.waiting_for_code ? (
        <Group align="flex-end" gap="xs">
          <TextInput
            label={`The code sent to ${held.data.waiting_for_code}`}
            value={code}
            onChange={(e) => setCode(e.currentTarget.value)}
            inputMode="numeric"
            autoComplete="one-time-code"
            maxLength={12}
          />
          <Button
            loading={busy}
            disabled={!codeFrom(code)}
            onClick={() => void run(async () => { await post("/api/email/verify", { code: codeFrom(code) }); setCode(""); onVerified?.(); })}
          >
            Verify
          </Button>
        </Group>
      ) : (
        <Group align="flex-end" gap="xs">
          <TextInput label="Email" type="email" autoComplete="email" value={address} onChange={(e) => setAddress(e.currentTarget.value)} />
          <Button loading={busy} disabled={!address.includes("@")} onClick={() => void run(() => post("/api/email", { address }))}>
            Send a code
          </Button>
        </Group>
      )}
      {error && <Alert color="ember" role="alert">{error}</Alert>}
    </Stack>
  );
}
