// The account's passkeys (B3): add one on this device, see when each was last used, remove one.
// Shown only when the directory has passkeys on; the directory refuses to remove the last way in.

import { Alert, Button, Group, Stack, Text, TextInput, Title } from "@mantine/core";
import { useState } from "react";
import { messageOf, post, when } from "../../api/client";
import { useApi } from "../../api/hooks";
import { ConfirmButton } from "../../components/ConfirmButton";
import { addPasskey, passkeyMessage, passkeysWork } from "./webauthn";

/** As GET /api/passkeys lists them (bins/vox-directory/src/passkeys.rs). */
interface Listed {
  passkeys: { id: number; name: string; created: number; used: number | null }[];
  most: number;
  may_remove: boolean;
}

export function Passkeys({ onChanged }: { onChanged?: () => void }) {
  const list = useApi<Listed>("/api/passkeys");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  if (!list.data) return null;
  const keys = list.data.passkeys;
  const full = keys.length >= list.data.most;

  async function add() {
    setBusy(true);
    setError(undefined);
    try {
      await addPasskey(name.trim());
      setName("");
      await list.reload();
      onChanged?.();
    } catch (err) {
      setError(passkeyMessage(err) ?? messageOf(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Stack gap="xs">
      <Title order={3} fz="md">
        Passkeys
      </Title>
      <Text c="moon.5" fz="sm">
        Sign in with your fingerprint, face or screen lock instead of a password.
      </Text>
      {keys.map((k) => (
        <Group key={k.id} justify="space-between" wrap="nowrap" gap="sm">
          <div>
            <Text fz="sm">{k.name}</Text>
            <Text c="moon.5" fz="xs">
              Added {when(k.created)}
              {k.used ? `, last used ${when(k.used)}` : ", not used yet"}
            </Text>
          </div>
          <ConfirmButton
            size="xs"
            confirm="Remove it?"
            disabled={!list.data?.may_remove}
            onConfirm={async () => {
              setError(undefined);
              try {
                await post("/api/passkeys/remove", { id: k.id });
                await list.reload();
                onChanged?.();
              } catch (err) {
                setError(messageOf(err));
              }
            }}
          >
            Remove
          </ConfirmButton>
        </Group>
      ))}
      {keys.length > 0 && !list.data.may_remove && (
        <Text c="moon.5" fz="xs">
          It's the only way you can sign in: add another before removing it.
        </Text>
      )}
      {passkeysWork() ? (
        !full && (
          <Group gap="xs" wrap="nowrap" align="flex-end">
            <TextInput
              size="xs"
              aria-label="Passkey name"
              placeholder="Name it (this phone, my laptop)"
              maxLength={40}
              value={name}
              onChange={(e) => setName(e.currentTarget.value)}
              style={{ flex: 1 }}
            />
            <Button size="xs" loading={busy} onClick={() => void add()}>
              Add a passkey
            </Button>
          </Group>
        )
      ) : (
        <Text c="moon.5" fz="xs">
          This browser can't make passkeys.
        </Text>
      )}
      {error && (
        <Alert color="ember" role="alert">
          {error}
        </Alert>
      )}
    </Stack>
  );
}
