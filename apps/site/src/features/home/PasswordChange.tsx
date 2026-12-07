// Setting or changing your password from the start page: a link that opens a small form. Refusals
// show as text. Only the browser's session can do this (the directory refuses the launcher's
// credential), so the form lives here and not in the launcher.

import { Anchor, Button, Group, PasswordInput, Stack, Text } from "@mantine/core";
import { useState } from "react";
import { messageOf, post } from "../../api/client";

export function PasswordChange() {
  const [open, setOpen] = useState(false);
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [done, setDone] = useState(false);

  const reset = () => {
    setOpen(false);
    setError(undefined);
    setCurrent("");
    setPassword("");
  };

  if (!open) {
    return (
      <Stack gap={4} align="center">
        <Anchor
          component="button"
          type="button"
          fz="sm"
          onClick={() => {
            setDone(false);
            setOpen(true);
          }}
        >
          Set or change your password
        </Anchor>
        {done && (
          <Text c="moon.5" fz="xs">
            Your password is saved.
          </Text>
        )}
      </Stack>
    );
  }

  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        setError(undefined);
        try {
          await post("/api/password", { current: current || undefined, password });
          reset();
          setDone(true);
        } catch (err) {
          setError(messageOf(err));
        } finally {
          setBusy(false);
        }
      }}
    >
      <Stack gap="xs">
        <PasswordInput
          label="Current password"
          description="Needed only if you already have a password."
          value={current}
          onChange={(e) => setCurrent(e.currentTarget.value)}
          autoComplete="current-password"
        />
        <PasswordInput
          label="New password"
          description="8 to 128 characters."
          value={password}
          onChange={(e) => setPassword(e.currentTarget.value)}
          autoComplete="new-password"
          minLength={8}
          maxLength={128}
          required
          error={error}
        />
        <Group gap="xs">
          <Button type="submit" size="xs" loading={busy}>
            Save
          </Button>
          <Button type="button" size="xs" variant="default" onClick={reset}>
            Cancel
          </Button>
        </Group>
      </Stack>
    </form>
  );
}
