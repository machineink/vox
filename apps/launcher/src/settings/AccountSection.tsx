// Account (mock 6, what exists today): the signed-in name, the sign-in state and Sign out. The
// character, devices and privacy parts come with L5. The state and the calls are the window's own
// (Account.tsx, owned by App), the same ones the rail's control uses.

import { Button, Stack } from "@mantine/core";
import { accountName, accountView } from "../api";
import type { AccountHandle } from "../Account";
import { Card, Head, Row } from "./parts";

export function AccountSection({ account }: { account: AccountHandle }) {
  const view = accountView(account.state, account.signingIn);
  const name = account.state?.signed_in ? accountName(account.state) : "No account";
  const state =
    view === "signing-in"
      ? "Signing in… finish in your browser."
      : view === "signed-in"
        ? "You are signed in."
        : "You are signed out.";

  return (
    <Stack gap="md">
      <Head title="Account" sub="One account for Vox and vox.fail." />
      <Card title="You">
        <Row first label={name} hint={state}>
          {view === "signed-out" && <Button onClick={() => void account.start()}>Sign in</Button>}
          {view === "signing-in" && (
            <Button variant="default" onClick={() => void account.cancel()}>
              Cancel
            </Button>
          )}
          {view === "signed-in" && (
            <Button variant="default" onClick={() => void account.leave()}>
              Sign out
            </Button>
          )}
        </Row>
      </Card>
    </Stack>
  );
}
