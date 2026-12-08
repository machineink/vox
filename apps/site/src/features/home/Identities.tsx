// The sites linked to this account, and unlinking one (B3.1). The directory refuses to unlink the
// last way in; the button is off then, and the directory checks again.

import { Alert, Button, Group, Stack, Text } from "@mantine/core";
import { useState } from "react";
import { api, messageOf, post } from "../../api/client";
import { useLoad } from "../../api/hooks";
import { SITES } from "./SignIn";

interface Linked {
  identities: { site: string; linked_at: number }[];
  password: boolean;
  may_unlink: boolean;
}

export function Identities({ onChanged }: { onChanged?: () => void }) {
  const list = useLoad<Linked>(() => api("/api/identities"), []);
  const [error, setError] = useState<string>();
  if (!list.data || list.data.identities.length === 0) return null;
  return (
    <Stack gap={4}>
      {list.data.identities.map((i) => (
        <Group key={i.site} gap="xs">
          <Text fz="sm" c="moon.5">Signed in with {SITES[i.site] ?? i.site}</Text>
          <Button
            size="compact-xs"
            variant="subtle"
            color="moon"
            disabled={!list.data?.may_unlink}
            title={list.data?.may_unlink ? undefined : "It's the only way you can sign in"}
            onClick={async () => {
              setError(undefined);
              try {
                await post("/api/identities/unlink", { site: i.site });
                await list.reload();
                onChanged?.();
              } catch (e) {
                setError(messageOf(e));
              }
            }}
          >
            Unlink
          </Button>
        </Group>
      ))}
      {error && <Alert color="ember" role="alert">{error}</Alert>}
    </Stack>
  );
}
