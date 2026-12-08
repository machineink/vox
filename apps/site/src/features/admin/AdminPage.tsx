// /admin: the site's settings, who holds site roles, and the audit log (B8). Site admins change
// things; staff read. Everything here is checked again by the directory.

import { Alert, Button, Container, Group, Loader, NumberInput, Paper, Select, Stack, Switch, Table, Text, TextInput, Title } from "@mantine/core";
import { useState, type ReactNode } from "react";
import { api, messageOf, post, when } from "../../api/client";
import { useApi, useLoad } from "../../api/hooks";
import type { Me } from "../../api/types";
import { Problem } from "../../components/Problem";
import { mayChange, mayRead, numberFrom, ROLES, type AuditEntry, type RoleHeld, type Setting } from "./admin";

export function AdminPage() {
  const me = useApi<Me & { site_roles?: string[] }>("/api/me");
  if (me.error) return <Frame><Problem error={me.error} /></Frame>;
  if (!me.data) return <Frame><Loader mx="auto" display="block" /></Frame>;
  if (!mayRead(me.data.site_roles)) return <Frame><Text>You don't have a site role.</Text></Frame>;
  return <Tools canChange={mayChange(me.data.site_roles)} />;
}

function Tools({ canChange }: { canChange: boolean }) {
  const settings = useLoad<{ settings: Setting[] }>(() => api("/api/admin/settings"), []);
  const roles = useLoad<{ roles: RoleHeld[] }>(() => api("/api/admin/roles"), []);
  const audit = useLoad<{ entries: AuditEntry[] }>(() => api("/api/admin/audit?limit=50"), []);
  const [error, setError] = useState<string>();

  async function run(work: () => Promise<unknown>) {
    setError(undefined);
    try {
      await work();
      void settings.reload();
      void roles.reload();
      void audit.reload();
    } catch (e) {
      setError(messageOf(e));
    }
  }

  return (
    <Frame>
      {error && <Alert color="ember" role="alert" mb="md">{error}</Alert>}
      <Title order={3} fz="md" mb="xs">Settings</Title>
      {settings.error && <Problem error={settings.error} />}
      <Stack gap="sm" mb="xl">
        {settings.data?.settings.map((s) => (
          <SettingRow key={`${s.key}:${String(s.value)}`} s={s} disabled={!canChange} onSet={(value) => run(() => api("/api/admin/settings", "PUT", { key: s.key, value }))} />
        ))}
      </Stack>

      <Title order={3} fz="md" mb="xs">Site roles</Title>
      {roles.error && <Problem error={roles.error} />}
      <Table mb="sm">
        <Table.Tbody>
          {roles.data?.roles.map((r) => (
            <Table.Tr key={`${r.account}${r.role}`}>
              <Table.Td>{r.name}</Table.Td>
              <Table.Td>{r.role}</Table.Td>
              <Table.Td>
                {canChange && (
                  <Button size="xs" variant="default" onClick={() => void run(() => post("/api/admin/roles", { name: r.name, role: r.role, grant: false }))} aria-label={`Take ${r.role} from ${r.name}`}>
                    Remove
                  </Button>
                )}
              </Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
      {canChange && <GrantRole onGrant={(name, role) => run(() => post("/api/admin/roles", { name, role, grant: true }))} />}

      <Title order={3} fz="md" mt="xl" mb="xs">Alpha codes</Title>
      <AlphaCodes />

      <Title order={3} fz="md" mt="xl" mb="xs">Audit log</Title>
      {audit.error && <Problem error={audit.error} />}
      <Table fz="sm">
        <Table.Tbody>
          {audit.data?.entries.map((e) => (
            <Table.Tr key={e.id}>
              <Table.Td>{when(e.at)}</Table.Td>
              <Table.Td>{e.actor === "operator" ? "operator" : "an admin"}</Table.Td>
              <Table.Td>{e.action}</Table.Td>
              <Table.Td>{e.target}</Table.Td>
              <Table.Td>{e.detail}</Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
    </Frame>
  );
}

interface IssuedCode {
  id: number;
  uses: number;
  left: number;
  expires: number;
}

/** Issue alpha codes (B7) and see the ones you issued. A code's text is shown once, here, and never again. */
function AlphaCodes() {
  const mine = useLoad<{ codes: IssuedCode[] }>(() => api("/api/alpha/codes"), []);
  const [uses, setUses] = useState("1");
  const [days, setDays] = useState("14");
  const [shown, setShown] = useState<string>();
  const [error, setError] = useState<string>();
  async function issue() {
    setError(undefined);
    try {
      const r = await post<{ code: string }>("/api/alpha/codes", { uses: Number(uses), days: Number(days) });
      setShown(r.code);
      void mine.reload();
    } catch (e) {
      setError(messageOf(e));
    }
  }
  return (
    <Stack gap="xs">
      <Group align="flex-end" gap="xs">
        <TextInput label="Uses" w={80} value={uses} onChange={(e) => setUses(e.currentTarget.value)} />
        <TextInput label="Days" w={80} value={days} onChange={(e) => setDays(e.currentTarget.value)} />
        <Button onClick={() => void issue()}>Make a code</Button>
      </Group>
      {shown && (
        <Alert color="moon" role="status">
          New code (shown once): <b>{shown}</b>
        </Alert>
      )}
      {error && <Alert color="ember" role="alert">{error}</Alert>}
      {mine.data && mine.data.codes.length > 0 && (
        <Table fz="sm">
          <Table.Tbody>
            {mine.data.codes.map((c) => (
              <Table.Tr key={c.id}>
                <Table.Td>#{c.id}</Table.Td>
                <Table.Td>{c.left} of {c.uses} left</Table.Td>
                <Table.Td>until {when(c.expires)}</Table.Td>
                <Table.Td>
                  {c.left > 0 && (
                    <Button size="xs" variant="default" onClick={() => void post("/api/alpha/revoke", { id: c.id }).then(() => mine.reload()).catch((e) => setError(messageOf(e)))}>
                      End
                    </Button>
                  )}
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      )}
    </Stack>
  );
}

function SettingRow({ s, disabled, onSet }: { s: Setting; disabled: boolean; onSet: (v: boolean | number) => Promise<void> }) {
  const [text, setText] = useState(String(s.value));
  const valid = s.kind === "number" ? numberFrom(text, s) : undefined;
  return (
    <Group justify="space-between" wrap="nowrap">
      <div>
        <Text>{s.says}</Text>
        <Text size="xs" c="moon.5">{s.key}, default {String(s.default)}</Text>
      </div>
      {s.kind === "bool" ? (
        <Switch checked={s.value === true} disabled={disabled} onChange={(e) => void onSet(e.currentTarget.checked)} aria-label={s.says} />
      ) : (
        <Group gap="xs" wrap="nowrap">
          <NumberInput w={110} value={text} min={s.least} max={s.most} allowDecimal={false} disabled={disabled} onChange={(v) => setText(String(v))} aria-label={s.says} />
          <Button size="xs" disabled={disabled || valid === undefined || valid === s.value} onClick={() => valid !== undefined && void onSet(valid)}>
            Save
          </Button>
        </Group>
      )}
    </Group>
  );
}

function GrantRole({ onGrant }: { onGrant: (name: string, role: string) => Promise<void> }) {
  const [name, setName] = useState("");
  const [role, setRole] = useState<string>("staff");
  return (
    <Group align="flex-end" gap="xs">
      <TextInput label="Account name" value={name} onChange={(e) => setName(e.currentTarget.value)} />
      <Select label="Role" data={[...ROLES]} value={role} onChange={(v) => v && setRole(v)} allowDeselect={false} w={160} />
      <Button disabled={!name.trim()} onClick={() => void onGrant(name.trim(), role).then(() => setName(""))}>
        Give
      </Button>
    </Group>
  );
}

function Frame({ children }: { children: ReactNode }) {
  return (
    <Container size="md" component="main" py={{ base: "xl", sm: 60 }}>
      <Paper shadow="sm" p="xl" aria-live="polite">
        <Title order={2} fz="xl" mb="md">Site admin</Title>
        {children}
      </Paper>
    </Container>
  );
}
