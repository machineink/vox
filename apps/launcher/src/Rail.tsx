// The left rail: Vox, Stream (Vox Stream), Character, Crews and Editor (not built: a disabled item
// marked Soon), a divider, then Diagnostics and Settings, and the signed-in account at the bottom.
// Collections are not on the rail: they are a section of Vox's Installations tab.

import { Badge, Box, Divider, Flex, NavLink, Text } from "@mantine/core";
import type { ReactNode } from "react";
import { inWorldChip } from "./api";

/** The pages the rail can show. "editor" is a placeholder page; its item is not yet a link. */
export type View = "vox" | "stream" | "character" | "crews" | "editor" | "diagnostics" | "settings";

interface Props {
  view: View;
  onView: (view: View) => void;
  /** Friends who are in a world (the chip on Crews); null while they are not read. */
  inWorld: number | null;
  /** Crash records not seen and failed sends (the Diagnostics badge); 0 shows none. */
  attention?: number;
  /** The account control, shown at the bottom of the rail. */
  account: ReactNode;
}

/** One rail item: a button, so the keyboard reaches it (a NavLink without an href is not focusable). */
function Item(p: {
  view: View;
  to: View;
  onView: (view: View) => void;
  label: string;
  description?: string;
  right?: ReactNode;
  disabled?: boolean;
}) {
  return (
    <NavLink
      component="button"
      type="button"
      active={p.view === p.to}
      disabled={p.disabled}
      onClick={() => p.onView(p.to)}
      label={p.label}
      description={p.description}
      rightSection={p.right}
      mx="xs"
      style={{ borderRadius: 10 }}
    />
  );
}

export function Rail({ view, onView, inWorld, attention = 0, account }: Props) {
  const item = { view, onView };
  return (
    <Flex direction="column" w={232} miw={232} bg="dark.8" style={{ borderRight: "1px solid rgba(255,255,255,0.12)", overflowY: "auto", overflowX: "hidden" }}>
      <Box px="md" pt="lg" pb="md">
        <Flex align="center" gap={10}>
          <Mark />
          <Text ff="heading" fz={24} fw={700} lh={1} style={{ letterSpacing: 1 }}>
            VOX
          </Text>
        </Flex>
        <Text size="xs" c="dimmed" mt={6}>
          Build it, script it, share it.
        </Text>
      </Box>

      <Item {...item} to="vox" label="Vox" description="Play the game" />
      <Item {...item} to="stream" label="Stream" description="Talk as a block character" />
      <Item {...item} to="character" label="Character" description="Who you are, what you wear" />
      <Item
        {...item}
        to="crews"
        label="Crews"
        description="Your friends and groups"
        right={
          inWorld ? (
            <Badge color="green" variant="light" size="sm">
              {inWorldChip(inWorld)}
            </Badge>
          ) : undefined
        }
      />
      <Item
        {...item}
        to="editor"
        label="Editor"
        description="Build worlds on your desk"
        disabled
        right={
          <Badge color="gray" variant="light" size="sm">
            Soon
          </Badge>
        }
      />

      <Divider my="sm" mx="md" color="rgba(255,255,255,0.12)" />

      <Item
        {...item}
        to="diagnostics"
        label="Diagnostics"
        right={
          attention > 0 ? (
            <Badge color="red" variant="light" size="sm">
              {attention}
            </Badge>
          ) : undefined
        }
      />
      <Item {...item} to="settings" label="Settings" />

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
