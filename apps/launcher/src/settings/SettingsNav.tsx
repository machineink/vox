// The Settings page's second column (mocks 3, 4, 6 and 7): the sections, grouped by the product they
// belong to. Vox Avatar has one section so far, Stream & OBS (settings/AvatarSection.tsx).

import { Box, NavLink, Text } from "@mantine/core";

/** The sections of the Settings page. Graphics, controls and voice are the game's files. */
export type Section = "graphics" | "controls" | "voice" | "packs" | "avatar" | "account" | "launcher";

/** The sections whose files the game reads: they share one Save and Revert. */
export const GAME_SECTIONS: Section[] = ["graphics", "controls", "voice"];

interface Props {
  section: Section;
  onSection: (section: Section) => void;
}

export function SettingsNav({ section, onSection }: Props) {
  return (
    <Box w={214} miw={214} py="lg" px="xs" style={{ borderRight: "1px solid var(--mantine-color-dark-4)" }}>
      <Heading>Vox</Heading>
      <Item section="graphics" current={section} onSection={onSection} label="Graphics & detail" />
      <Item section="controls" current={section} onSection={onSection} label="Controls" />
      <Item section="voice" current={section} onSection={onSection} label="Voice & audio" />
      <Item section="packs" current={section} onSection={onSection} label="Collections" />

      <Heading>Vox Avatar</Heading>
      <Item section="avatar" current={section} onSection={onSection} label="Stream & OBS" />

      <Heading>You</Heading>
      <Item section="account" current={section} onSection={onSection} label="Account" />

      <Heading>Launcher</Heading>
      <Item section="launcher" current={section} onSection={onSection} label="Updates & storage" />
    </Box>
  );
}

function Heading({ children }: { children: string }) {
  return (
    <Text size="xs" fw={700} c="dimmed" tt="uppercase" px="md" pt="md" pb={6} style={{ letterSpacing: 1.5 }}>
      {children}
    </Text>
  );
}

function Item({
  section,
  current,
  onSection,
  label,
}: {
  section: Section;
  current: Section;
  onSection: (section: Section) => void;
  label: string;
}) {
  // A button, so the keyboard reaches it (a NavLink without an href is not focusable).
  return (
    <NavLink
      component="button"
      type="button"
      active={current === section}
      onClick={() => onSection(section)}
      label={label}
      mx="xs"
      style={{ borderRadius: 8 }}
    />
  );
}
