// Account (mock 6): the signed-in name and the sign-in state; the character and the wardrobe's count;
// the launcher's signed-in devices; the friends switch (friends see which world you are in, off by
// default). Name, password, device sign-out and the linked sign-ins are changed on vox.fail, which
// opens in the browser: the device credential cannot do those (launcher-v2.md). The state and the
// calls are the window's own (Account.tsx, owned by App); the friends are App's read too.

import { Button, Group, Stack, Switch, Text } from "@mantine/core";
import { useEffect, useState } from "react";
import {
  accountDevices,
  accountName,
  accountProfile,
  accountView,
  openSite,
  socialAction,
  usedAgo,
  wearCount,
  type AccountDevice,
  type AccountProfile,
  type People,
} from "../api";
import type { AccountHandle } from "../Account";
import { Card, Head, Row } from "./parts";

interface Props {
  /** Whether the Settings page is shown: the profile and devices are read again each time it is. */
  active: boolean;
  account: AccountHandle;
  /** The friends read (App's); its presence switch is this section's. Null while not read. */
  friends: People | null;
  onReloadFriends: () => Promise<void>;
  onError: (message: string | null) => void;
}

export function AccountSection({ active, account, friends, onReloadFriends, onError }: Props) {
  const view = accountView(account.state, account.signingIn);
  const signedIn = view === "signed-in";
  const name = account.state?.signed_in ? accountName(account.state) : "No account";
  const state =
    view === "signing-in"
      ? "Signing in… finish in your browser."
      : view === "signed-in"
        ? "You are signed in."
        : "You are signed out.";

  const [profile, setProfile] = useState<AccountProfile | null>(null);
  const [devices, setDevices] = useState<AccountDevice[] | null>(null);
  // Read while signed in, and read again each time the page is shown so the "used" times are current;
  // dropped when the account is gone.
  useEffect(() => {
    if (!signedIn) {
      setProfile(null);
      setDevices(null);
      return;
    }
    if (!active) return;
    accountProfile()
      .then(setProfile)
      .catch((e: unknown) => onError(String(e)));
    accountDevices()
      .then(setDevices)
      .catch((e: unknown) => onError(String(e)));
  }, [signedIn, active, onError]);

  async function setPresence(on: boolean) {
    onError(null);
    try {
      await socialAction("presence", { presence: on });
      await onReloadFriends();
    } catch (e) {
      onError(String(e));
    }
  }

  const now = Math.floor(Date.now() / 1000);

  return (
    <Stack gap="md">
      <Head title="Account" sub="One account for Vox and vox.fail." />
      {view === "signed-out" && (
        <Card title="You">
          <Row first label={name} hint={state}>
            <Group gap="xs">
              <Button onClick={() => void account.start()}>Sign in</Button>
              <Button variant="default" onClick={() => void account.startWithCode()}>
                Sign in with a phone
              </Button>
            </Group>
          </Row>
        </Card>
      )}
      {view === "signing-in" && (
        <Card title="You">
          <Row first label={name} hint={state}>
            <Button variant="default" onClick={() => void account.cancel()}>
              Cancel
            </Button>
          </Row>
        </Card>
      )}
      {signedIn && (
        <Group align="flex-start" gap="md" wrap="wrap">
          <Stack gap="md" style={{ flex: "1 1 320px", minWidth: 0 }}>
            <Card title="You">
              <Row first label={name} hint={state}>
                <Button variant="default" onClick={() => void openSite("account")}>
                  Change name ↗
                </Button>
              </Row>
              <Row
                label="Character"
                hint={profile?.character ? `${wearCount(profile.character.wear)} wardrobe items` : "No character yet"}
              >
                <Button variant="default" onClick={() => void openSite("account")}>
                  Edit ↗
                </Button>
              </Row>
              <Row label="Password" hint="Set one to sign in without Steam (on vox.fail)">
                <Button variant="default" onClick={() => void openSite("account")}>
                  Set ↗
                </Button>
              </Row>
            </Card>
            <Card title="Signed-in devices">
              {devices === null && <Text size="sm" c="dimmed">Reading the launchers.</Text>}
              {devices !== null && devices.length === 0 && <Text size="sm" c="dimmed">No launcher is signed in.</Text>}
              {(devices ?? []).map((d, i) => (
                <Row key={d.id} first={i === 0} label={d.name} hint={usedAgo(d.used, now)} />
              ))}
              <Group mt="sm">
                <Button variant="default" onClick={() => void openSite("account")}>
                  Manage on vox.fail ↗
                </Button>
              </Group>
            </Card>
          </Stack>
          <Stack gap="md" style={{ flex: "1 1 320px", minWidth: 0 }}>
            <Card title="Linked sign-ins">
              <Row first label="Steam and Discord" hint="Linked and unlinked on vox.fail">
                <Button variant="default" onClick={() => void openSite("account")}>
                  Open ↗
                </Button>
              </Row>
            </Card>
            <Card title="Privacy">
              {friends === null && <Text size="sm" c="dimmed">Reading your friends.</Text>}
              <Row first label="Friends see which world you are in" hint="Off by default; on lets friends Join you">
                <Switch
                  aria-label="Friends see which world you are in"
                  disabled={friends === null}
                  checked={friends?.presence ?? false}
                  onChange={(e) => void setPresence(e.currentTarget.checked)}
                />
              </Row>
            </Card>
            <Group>
              <Button variant="subtle" color="ember" onClick={() => void account.leave()}>
                Sign out of the launcher
              </Button>
            </Group>
          </Stack>
        </Group>
      )}
    </Stack>
  );
}
