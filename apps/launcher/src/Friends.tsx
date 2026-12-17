// The Friends page (mock 5): three tabs, Friends, Requests and Crews. Friends lists each friend
// with where they are, and a Join for a listed world. Join makes that world the installation's
// start world and opens the Vox page; Play starts it there, since Play owns the game's running
// state. The people come from App (one read, shared with the rail's count and Settings · Account),
// and each action reads them again. Every change goes through Rust (api.ts socialAction). Removing
// a friend asks first (Confirm.tsx): the friend would have to accept a new request to come back.

import { Alert, Box, Button, Group, Select, Stack, Tabs, Text, TextInput } from "@mantine/core";
import { useState } from "react";
import {
  canJoin,
  friendWhere,
  friendsInWorld,
  inWorldChip,
  invitedLine,
  joinProfile,
  raidLine,
  saveProfile,
  selectedProfile,
  socialAction,
  type Friend,
  type People,
  type Profiles as Book,
  type SocialAction,
} from "./api";
import { Confirm } from "./Confirm";
import type { View } from "./Rail";
import { Card, Row } from "./settings/parts";

interface Props {
  people: People | null;
  signedIn: boolean;
  /** A sign-in is waiting in the browser or on a phone. */
  signingIn: boolean;
  /** Starts the sign-in (the same one as the rail's button). */
  onSignIn: () => void;
  book: Book | null;
  onBook: (book: Book) => void;
  onView: (view: View) => void;
  /** Reads the people again (App's read). */
  onReload: () => Promise<void>;
  onError: (message: string | null) => void;
  /** The tab the page opens on (the rail's Crews item opens on "crews"). */
  startTab?: "friends" | "requests" | "crews";
}

export function Friends({ people, signedIn, signingIn, onSignIn, book, onBook, onView, onReload, onError, startTab = "friends" }: Props) {
  const [tab, setTab] = useState<string | null>(startTab);
  const [name, setName] = useState("");
  const [crewName, setCrewName] = useState("");
  const [kind, setKind] = useState<string | null>("group");
  // The name typed for each crew this player leads, by crew id.
  const [invites, setInvites] = useState<Record<number, string>>({});
  // The friend Remove was pressed on, until the player answers the question.
  const [removing, setRemoving] = useState<string | null>(null);

  if (!signedIn) {
    return (
      <Box p="xl">
        <Alert color="gray" title="Sign in to see your friends" maw={640}>
          <Stack gap="sm" align="flex-start">
            <Text size="sm">Your friends and crews are your account's.</Text>
            <Button onClick={onSignIn} disabled={signingIn}>
              {signingIn ? "Signing in…" : "Sign in"}
            </Button>
          </Stack>
        </Alert>
      </Box>
    );
  }
  if (!people) {
    return (
      <Box p="xl">
        <Text c="dimmed">Reading your friends.</Text>
      </Box>
    );
  }

  // One action: true when it went through (the people are read again then).
  async function run(action: SocialAction, body: Record<string, unknown>): Promise<boolean> {
    onError(null);
    try {
      await socialAction(action, body);
      await onReload();
      return true;
    } catch (e) {
      onError(String(e));
      return false;
    }
  }

  // Join: the listed world becomes this installation's start world, then the Vox page shows it.
  async function join(friend: Friend) {
    const next = joinProfile(selectedProfile(book), friend);
    if (!next) return;
    onError(null);
    try {
      onBook(await saveProfile(next));
      onView("vox");
    } catch (e) {
      onError(String(e));
    }
  }

  const count = friendsInWorld(people.friends);

  return (
    <Stack gap="lg" p="xl">
      <Confirm
        opened={removing !== null}
        title="Remove this friend?"
        confirm="Remove"
        onCancel={() => setRemoving(null)}
        onConfirm={() => {
          const name = removing;
          setRemoving(null);
          if (name !== null) void run("unfriend", { name });
        }}
      >
        {removing} will no longer be your friend. To be friends again, one of you sends a new request.
      </Confirm>
      <Tabs value={tab} onChange={setTab} keepMounted>
        <Tabs.List>
          <Tabs.Tab value="friends" fz="sm" fw={700} tt="uppercase">
            Friends
          </Tabs.Tab>
          <Tabs.Tab value="requests" fz="sm" fw={700} tt="uppercase">
            Requests {people.asking.length > 0 && `(${people.asking.length})`}
          </Tabs.Tab>
          <Tabs.Tab value="crews" fz="sm" fw={700} tt="uppercase">
            Crews
          </Tabs.Tab>
        </Tabs.List>
      </Tabs>

      {tab === "friends" && (
        <Group align="flex-start" gap="md" wrap="wrap" style={{ alignItems: "flex-start" }}>
          <Stack gap="md" style={{ flex: "1.5 1 360px", minWidth: 0 }}>
            <Card title={`Friends · ${inWorldChip(count)}`}>
              {people.friends.length === 0 && <Text size="sm" c="dimmed">No friends yet. Send a request by name.</Text>}
              {people.friends.map((f, i) => (
                <Row key={f.name} first={i === 0} label={f.name} hint={friendWhere(f)}>
                  {canJoin(f) && (
                    <Button size="xs" onClick={() => void join(f)}>
                      Join
                    </Button>
                  )}
                  <Button size="xs" variant="default" onClick={() => setRemoving(f.name)}>
                    Remove
                  </Button>
                </Row>
              ))}
              {selectedProfile(book) && (
                <Text size="xs" c="dimmed" mt="sm">
                  Join sets {selectedProfile(book)?.name}&apos;s start world to that friend&apos;s world, then opens Vox.
                </Text>
              )}
            </Card>
          </Stack>
          <Stack gap="md" style={{ flex: "1 1 260px", minWidth: 0 }}>
            <Card title="Add a friend">
              <Group wrap="nowrap" gap="sm">
                <TextInput
                  aria-label="Their name"
                  placeholder="Their name"
                  value={name}
                  onChange={(e) => setName(e.currentTarget.value)}
                  style={{ flex: 1 }}
                />
                <Button
                  disabled={name.trim() === ""}
                  onClick={async () => {
                    if (await run("befriend", { name: name.trim() })) setName("");
                  }}
                >
                  Send
                </Button>
              </Group>
            </Card>
          </Stack>
        </Group>
      )}

      {tab === "requests" && (
        <Stack gap="md" maw={640}>
          <Card title="Asking you">
            {people.asking.length === 0 && <Text size="sm" c="dimmed">No one is asking to be your friend.</Text>}
            {people.asking.map((who, i) => (
              <Row key={who} first={i === 0} label={who}>
                <Button size="xs" onClick={() => void run("answer_friend", { name: who, accept: true })}>
                  Accept
                </Button>
                <Button size="xs" variant="default" onClick={() => void run("answer_friend", { name: who, accept: false })}>
                  Ignore
                </Button>
              </Row>
            ))}
          </Card>
          <Card title="You asked">
            {people.asked.length === 0 && <Text size="sm" c="dimmed">No requests waiting.</Text>}
            {people.asked.map((who, i) => (
              <Row key={who} first={i === 0} label={who} hint="Waiting for an answer" />
            ))}
          </Card>
          <Card title="Crew invites">
            {people.invites.length === 0 && <Text size="sm" c="dimmed">No crew invites.</Text>}
            {people.invites.map((inv, i) => (
              <Row key={inv.crew} first={i === 0} label={inv.name} hint={`From ${inv.by}`}>
                <Button size="xs" onClick={() => void run("answer_invite", { crew: inv.crew, accept: true })}>
                  Accept
                </Button>
                <Button size="xs" variant="default" onClick={() => void run("answer_invite", { crew: inv.crew, accept: false })}>
                  Ignore
                </Button>
              </Row>
            ))}
          </Card>
        </Stack>
      )}

      {tab === "crews" && (
        <Stack gap="md" maw={640}>
          <Card title="Crews">
            {people.crews.length === 0 && <Text size="sm" c="dimmed">You are in no crew.</Text>}
            {people.crews.map((c, i) => (
              <Stack key={c.id} gap="xs" py="xs" style={i === 0 ? undefined : { borderTop: "1px solid var(--mantine-color-dark-4)" }}>
                <Row
                  first
                  label={c.name}
                  hint={[
                    `${c.kind === "party" ? "Raid party" : "Group"} · ${c.members.length} of ${c.max} · ${c.members.map((m) => m.name).join(", ")}`,
                    raidLine(c.raid),
                    invitedLine(c.invited),
                  ]
                    .filter((part): part is string => part !== null)
                    .join(" · ")}
                >
                  <Button size="xs" variant="default" onClick={() => void run("leave_crew", { crew: c.id })}>
                    Leave
                  </Button>
                </Row>
                {c.you_lead && (
                  <Group wrap="nowrap" gap="sm">
                    <TextInput
                      aria-label={`Invite to ${c.name}`}
                      placeholder="Their name"
                      value={invites[c.id] ?? ""}
                      onChange={(e) => setInvites({ ...invites, [c.id]: e.currentTarget.value })}
                      style={{ flex: 1 }}
                    />
                    <Button
                      size="xs"
                      disabled={(invites[c.id] ?? "").trim() === ""}
                      onClick={async () => {
                        if (await run("invite", { crew: c.id, name: (invites[c.id] ?? "").trim() })) {
                          setInvites({ ...invites, [c.id]: "" });
                        }
                      }}
                    >
                      Invite
                    </Button>
                  </Group>
                )}
              </Stack>
            ))}
          </Card>
          <Card title="New crew">
            <Group wrap="nowrap" gap="sm">
              <TextInput
                aria-label="Crew name"
                placeholder="Crew name"
                value={crewName}
                onChange={(e) => setCrewName(e.currentTarget.value)}
                style={{ flex: 1 }}
              />
              <Select
                aria-label="Kind of crew"
                value={kind}
                onChange={setKind}
                allowDeselect={false}
                data={[
                  { value: "group", label: "Group" },
                  { value: "party", label: "Raid party" },
                ]}
                w={150}
              />
              <Button
                disabled={crewName.trim() === "" || kind === null}
                onClick={async () => {
                  if (kind && (await run("new_crew", { kind, name: crewName.trim() }))) setCrewName("");
                }}
              >
                Create
              </Button>
            </Group>
          </Card>
        </Stack>
      )}
    </Stack>
  );
}
