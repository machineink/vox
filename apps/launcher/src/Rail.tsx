// The left rail: the games (Vox, Vox Avatar), the launcher's pages (Friends, Settings) and the
// signed-in account at the bottom. What's new (launcher-v2.md) is not listed until the launcher can
// read the notes: a disabled item led nowhere.

import { Badge, Box, Flex, NavLink, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { inWorldChip } from "./api";

/** The pages the rail can show. */
export type View = "vox" | "avatar" | "friends" | "diagnostics" | "settings";

interface Props {
  view: View;
  onView: (view: View) => void;
  /** Friends who are in a world (the chip); null while they are not read. */
  inWorld: number | null;
  /** Crash records not seen and failed sends (the Diagnostics badge); 0 shows none. */
  attention?: number;
  /** The account control, shown at the bottom of the rail. */
  account: ReactNode;
}

export function Rail({ view, onView, inWorld, attention = 0, account }: Props) {
  return (
    <Flex direction="column" w={232} miw={232} bg="dark.8" style={{ borderRight: "1px solid rgba(255,255,255,0.12)" }}>
      <Flex align="center" gap={10} px="md" pt="lg" pb="md">
        <Mark />
        <Text ff="heading" fz={24} fw={700} lh={1} style={{ letterSpacing: 1 }}>
          VOX
        </Text>
      </Flex>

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
        active={view === "diagnostics"}
        onClick={() => onView("diagnostics")}
        label="Diagnostics"
        rightSection={
          attention > 0 ? (
            <Badge color="red" variant="light" size="sm">
              {attention}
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

      <Box mt="auto" p="md" style={{ borderTop: "1px solid rgba(255,255,255,0.12)" }}>
        {account}
      </Box>
    </Flex>
  );
}

/** The four-block amber mark: three blocks in an L and a gap, as a voxel corner. */
function Mark() {
  const block = { width: 11, height: 11, background: "var(--mantine-color-amber-6)", borderRadius: 2 } as const;
  return (
    <Box aria-hidden="true" style={{ display: "grid", gridTemplateColumns: "11px 11px", gap: 3 }}>
      <Box style={block} />
      <Box style={{ ...block, opacity: 0.55 }} />
      <Box style={{ ...block, opacity: 0.8 }} />
      <Box style={block} />
    </Box>
  );
}

/** A game's square mark until the games' pictures are in the bundle. */
function GameTile({ letter }: { letter: string }) {
  return (
    <Box w={38} h={38} bg="amber.6" c="#1a1205" ff="heading" fz={20} fw={700} style={{ borderRadius: 8, display: "grid", placeItems: "center" }}>
      {letter}
    </Box>
  );
}
