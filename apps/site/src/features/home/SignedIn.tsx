// Signed in: who you are, the way in, and the desktop app.

import { Alert, Anchor, Avatar, Button, CopyButton, Divider, Group, Stack, Text, Title } from "@mantine/core";
import { useEffect, useState } from "react";
import { api, findCast, messageOf, post } from "../../api/client";
import { useApi } from "../../api/hooks";
import type { Catalogue, Me, Token, Wallet } from "../../api/types";
import { Devices } from "./Devices";
import { DownloadButtons } from "./Downloads";
import { EmailForm } from "./EmailForm";
import { Identities } from "./Identities";
import { NameChange } from "./NameChange";
import { Passkeys } from "./Passkeys";
import { directoryUrl } from "../oauth/through";
import { PasswordChange } from "./PasswordChange";
import { SITES, siteError } from "./SignIn";

export function SignedIn({ me, onSignOut, onChanged }: { me: Me; onSignOut: () => void; onChanged: () => void }) {
  const cat = useApi<Catalogue>("/api/catalogue");
  const [authority, setAuthority] = useState<number>();
  useEffect(() => {
    api<Wallet>("/api/wallet")
      .then((w) => setAuthority(w.balances[0]?.amount))
      .catch(() => {});
  }, []);
  const c = findCast(cat.data, me.character?.model);
  const offered = me.sign_in_with ?? [];
  const linked = me.linked ?? [];
  // back from a site that couldn't be linked (?error=linked): say so, once
  const [fromSite] = useState(siteError);

  return (
    <Stack gap="lg">
      {fromSite && (
        <Alert color="ember" role="alert">
          {fromSite}
        </Alert>
      )}
      <Group gap="md" wrap="nowrap">
        <Avatar src={c ? `/assets/${c.portrait}` : undefined} size={72} radius="md" bg="moon.1" alt="" />
        <div>
          <Title order={2} fz="xl">
            {me.name}
            {me.tag && <Text span c="moon.5" fz="sm">#{me.tag}</Text>}
          </Title>
          {c && <Text c="moon.5">as {c.name}</Text>}
        </div>
      </Group>

      <NameChange me={me} onChanged={onChanged} />
      <EmailForm onVerified={onChanged} />
      <PasswordChange />

      <Stack gap="xs">
        <Button component="a" href="/play" size="lg">
          Play
        </Button>
        <Button component="a" href="/create" variant="default">
          Change your character
        </Button>
        <Button component="a" href="/edit" variant="default">
          Open the level editor
        </Button>
      </Stack>

      <Group justify="center" gap="xl">
        <Anchor href="/create#inventory">{authority !== undefined ? `${authority} authority, inventory` : "Inventory"}</Anchor>
        <Anchor href="/friends">Friends and raids</Anchor>
        <Anchor href="/workspaces">Workspaces</Anchor>
        <Anchor href={directoryUrl(me.sign_in_through, location.origin, "/apps")}>Apps signed in</Anchor>
      </Group>

      <Divider />

      <Stack gap="xs">
        <Title order={3} fz="md">
          Play on your desktop
        </Title>
        <Text c="moon.5" fz="sm">
          The desktop game draws further and runs faster. Install the launcher; it signs you in through this page
          and keeps the game up to date.
        </Text>
        <DownloadButtons size="xs" />
        {/* keyed by name: after a rename, a code copied earlier carries the old name */}
        <LaunchCode key={me.name} />
      </Stack>

      <Divider />

      <Devices />

      {offered.includes("passkey") && <Passkeys />}

      <Group gap="md" justify="center" c="moon.5" fz="sm">
        {linked.length > 0 && <Identities onChanged={onChanged} />}
        {offered
          .filter((s) => SITES[s] && !linked.includes(s))
          .map((s) => (
            <Anchor key={s} href={directoryUrl(me.sign_in_through, location.origin, `/auth/${s}`)} fz="sm">
              Link your {SITES[s] ?? s} account
            </Anchor>
          ))}
      </Group>

      <Button
        variant="subtle"
        color="gray"
        onClick={async () => {
          await post("/api/signout");
          onSignOut();
        }}
      >
        Sign out
      </Button>
    </Stack>
  );
}

/**
 * A launch code (a sign-in token for the desktop app), for a client started by hand: it takes it
 * after --token. The desktop launcher owns vox:// and signs in by itself (ADR 0007), so there is no
 * open-in-app button any more.
 */
function LaunchCode() {
  const [code, setCode] = useState<string>();
  const [note, setNote] = useState<string>();
  // one code per visit: the first button to need it fetches it, the others reuse it
  const fetchCode = async () => {
    if (code) return code;
    const t = await post<Token>("/api/token");
    setCode(t.token);
    return t.token;
  };
  return (
    <Stack gap="xs">
      <Group gap="sm">
        {code ? (
          <CopyButton value={code}>
            {({ copied, copy }) => (
              <Button size="xs" onClick={copy}>
                {copied ? "Copied" : "Copy launch code"}
              </Button>
            )}
          </CopyButton>
        ) : (
          <Button
            size="xs"
            onClick={async () => {
              try {
                const token = await fetchCode();
                await navigator.clipboard.writeText(token);
                setNote("Copied.");
              } catch (err) {
                setNote(messageOf(err));
              }
            }}
          >
            Copy launch code
          </Button>
        )}
        {code && (
          <Text c="moon.5" fz="sm">
            It works for a day.
          </Text>
        )}
      </Group>
      <Text c="moon.5" fz="sm">
        Only for a game started by hand, without the launcher: vox-client --token &lt;code&gt;.
      </Text>
      {note && (
        <Text c="moon.5" fz="sm">
          {note}
        </Text>
      )}
    </Stack>
  );
}
