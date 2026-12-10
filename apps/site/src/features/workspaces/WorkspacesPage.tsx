// /workspaces: the teams you are in, making one, and (for a member) who is in it with which
// roles. Roles are composable and none includes another; the directory checks every change.

import { Alert, Anchor, Button, Checkbox, Container, Group, Loader, Paper, Stack, Table, Text, TextInput, Title } from "@mantine/core";
import { useState, type ReactNode } from "react";
import { api, messageOf, post } from "../../api/client";
import { useApi, useLoad } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { InviteLink } from "../../components/InviteLink";
import { ROLES, ROLE_SAYS, canGiveOwner, canManage, cleanRoles, urnFromSearch, workspaceUrl, type WorkspaceDetail, type WorkspaceRow } from "./workspaces";

export function WorkspacesPage() {
  const me = useApi<Me>("/api/me");
  const urn = urnFromSearch(location.search);
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (!me.data.name) return <Frame><Text><Anchor href="/">Sign in</Anchor> to see your workspaces.</Text></Frame>;
  return <Frame>{urn ? <One urn={urn} /> : <List />}</Frame>;
}

function List() {
  const list = useLoad<{ workspaces: WorkspaceRow[] }>(() => api("/api/workspaces"), []);
  const [name, setName] = useState("");
  const [error, setError] = useState<string>();
  async function make() {
    setError(undefined);
    try {
      const r = await post<{ urn: string }>("/api/workspaces", { name: name.trim() });
      location.assign(workspaceUrl(r.urn));
    } catch (e) {
      setError(messageOf(e));
    }
  }
  return (
    <Stack gap="md">
      {list.error && <Problem error={list.error} />}
      {list.data?.workspaces.map((w) => (
        <Paper key={w.urn} withBorder p="sm">
          {w.personal ? (
            <Text>{w.name} <Text span c="moon.5" size="sm">(yours alone)</Text></Text>
          ) : (
            <Anchor href={workspaceUrl(w.urn)}>{w.name}</Anchor>
          )}
          <Text size="xs" c="moon.5">{w.roles.join(", ")}</Text>
        </Paper>
      ))}
      <Group align="flex-end" gap="xs">
        <TextInput label="A new workspace" value={name} onChange={(e) => setName(e.currentTarget.value)} maxLength={40} />
        <Button disabled={name.trim().length < 3} onClick={() => void make()}>Make it</Button>
      </Group>
      {error && <Alert color="ember" role="alert">{error}</Alert>}
    </Stack>
  );
}

function One({ urn }: { urn: string }) {
  const ws = useLoad<WorkspaceDetail>(() => api(`/api/workspaces/${urn}`), [urn]);
  const [error, setError] = useState<string>();
  async function run(work: () => Promise<unknown>): Promise<boolean> {
    setError(undefined);
    try {
      await work();
      void ws.reload();
      return true;
    } catch (e) {
      setError(messageOf(e));
      return false;
    }
  }
  if (ws.error) return <Problem error={ws.error} />;
  if (!ws.data) return <Loader mx="auto" display="block" />;
  const w = ws.data;
  const manage = canManage(w.roles);
  const owner = canGiveOwner(w.roles);
  return (
    <Stack gap="md">
      <Anchor href="/workspaces">All workspaces</Anchor>
      <Title order={3} fz="lg">{w.name}</Title>
      <Text size="sm" c="moon.5">You hold: {w.roles.join(", ") || "no role (you play and see what is internal)"}</Text>
      <Table>
        <Table.Tbody>
          {w.members.map((m) => (
            <Table.Tr key={m.account}>
              <Table.Td>{m.name}</Table.Td>
              <Table.Td>{m.roles.join(", ") || "member"}</Table.Td>
              <Table.Td>
                {(manage || owner) && (
                  <Button size="xs" variant="default" onClick={() => void run(() => post(`/api/workspaces/${urn}/members/remove`, { name: m.name }))} aria-label={`Remove ${m.name}`}>
                    Remove
                  </Button>
                )}
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      {(manage || owner) && <AddMember onAdd={(name, roles) => run(() => post(`/api/workspaces/${urn}/members`, { name, roles }))} />}
      {manage && (
        <Stack gap={4}>
          <Text fw={700} fz="sm">Invite by link</Text>
          <Text fz="xs" c="moon.5">Whoever opens it joins with no role; give roles above.</Text>
          <InviteLink kind="workspace" target={urn} what={w.name} />
        </Stack>
      )}
      {error && <Alert color="ember" role="alert">{error}</Alert>}
    </Stack>
  );
}

function AddMember({ onAdd }: { onAdd: (name: string, roles: string[]) => Promise<boolean> }) {
  const [name, setName] = useState("");
  const [roles, setRoles] = useState<string[]>([]);
  return (
    <Stack gap="xs">
      <TextInput label="Add, or change roles of, a member" description="An account's name" value={name} onChange={(e) => setName(e.currentTarget.value)} />
      <Checkbox.Group value={roles} onChange={setRoles}>
        <Stack gap={4}>
          {ROLES.map((r) => (
            <Checkbox key={r} value={r} label={`${r}: ${ROLE_SAYS[r]}`} />
          ))}
        </Stack>
      </Checkbox.Group>
      <Group>
        <Button disabled={!name.trim()} onClick={() => void onAdd(name.trim(), cleanRoles(roles)).then((ok) => ok && setName(""))}>
          Save
        </Button>
      </Group>
    </Stack>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="sm" component="main" py={{ base: "xl", sm: 60 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        <Title order={2} fz="xl" mb="md">Workspaces</Title>
        {children}
      </Paper>
    </Container>
  );
}
