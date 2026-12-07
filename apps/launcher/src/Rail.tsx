// The left rail: the games (Vox, Vox Avatar), the launcher's pages (Friends, Settings, What's new)
// and the signed-in account at the bottom. Vox, Vox Avatar, Friends and Settings are built; What's
// new stays listed, disabled, so the rail has its place (launcher-v2.md).

import { Badge, Box, Flex, NavLink, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { inWorldChip } from "./api";

/** The pages the rail can show. */
export type View = "vox" | "avatar" | "friends" | "settings";

interface Props {
  view: View;
  onView: (view: View) => void;
  /** Friends who are in a world (the chip); null while they are not read. */
  inWorld: number | null;
  /** The account control, shown at the bottom of the rail. */
  account: ReactNode;
}

export function Rail({ view, onView, inWorld, account }: Props) {
  return (
    <Flex direction="column" w={232} miw={232} bg="dark.8" style={{ borderRight: "1px solid var(--mantine-color-dark-9)" }}>
      <Text ff="heading" fz={26} lh={1} px="md" pt="lg" pb="md" style={{ letterSpacing: 1 }}>
        VOX
      </Text>

      <Text size="xs" fw={700} c="dimmed" tt="uppercase" px="md" pt="sm" pb={6} style={{ letterSpacing: 1.5 }}>
        Games
      </Text>
      {/* Buttons, so the keyboard reaches them (a NavLink without an href is not focusable). */}
      <NavLink
        component="button"
        type="button"
        active={view === "vox"}
        onClick={() => onView("vox")}
        label="Vox"
        description="vox.fail"
        leftSection={<GameTile letter="V" />}
        mx="xs"
        style={{ borderRadius: 10 }}
      />
      <NavLink
        component="button"
        type="button"
        active={view === "avatar"}
        onClick={() => onView("avatar")}
        label="Vox Avatar"
        description="for streaming"
        leftSection={<GameTile letter="A" />}
        mx="xs"
        style={{ borderRadius: 10 }}
      />

      <Text size="xs" fw={700} c="dimmed" tt="uppercase" px="md" pt="md" pb={6} style={{ letterSpacing: 1.5 }}>
        Launcher
      </Text>
      <NavLink
        component="button"
        type="button"
        active={view === "friends"}
        onClick={() => onView("friends")}
        label="Friends"
        rightSection={
          inWorld ? (
            <Badge color="green" variant="light" size="sm">
              {inWorldChip(inWorld)}
            </Badge>
          ) : undefined
        }
        mx="xs"
        style={{ borderRadius: 8 }}
      />
      <NavLink
        component="button"
        type="button"
        active={view === "settings"}
        onClick={() => onView("settings")}
        label="Settings"
        mx="xs"
        style={{ borderRadius: 8 }}
      />
      <NavLink label="What's new" disabled mx="xs" style={{ borderRadius: 8 }} />

      <Box mt="auto" p="md" style={{ borderTop: "1px solid var(--mantine-color-dark-4)" }}>
        {account}
      </Box>
    </Flex>
  );
}

/** A game's square mark until the games' pictures are in the bundle. */
function GameTile({ letter }: { letter: string }) {
  return (
    <Box w={38} h={38} bg="gate.6" c="white" ff="heading" fz={22} style={{ borderRadius: 8, display: "grid", placeItems: "center" }}>
      {letter}
    </Box>
  );
}
