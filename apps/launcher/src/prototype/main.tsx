// The clickable prototype of the redesigned Character page and Installations tab
// (docs/design/wearable-outfits.md), with fake data. Built by `bun run prototype` into
// dist-prototype/; it is not part of the launcher. The start state can be set in the address's hash
// (`#view=character&tab=wardrobe&slot=hat&being=blue&frame=site`), which the screenshots use.

import "@mantine/core/styles.css";
import "../launcher.css";

import { Anchor, Badge, Box, Divider, Flex, Group, MantineProvider, NavLink, Paper, SegmentedControl, Tabs, Text, Title } from "@mantine/core";
import { StrictMode, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { theme } from "../theme";
import { CharacterStudio, type StudioStart } from "./CharacterStudio";
import type { Slot, Worn } from "./data";
import { Installations } from "./Installations";

const hash = new URLSearchParams(location.hash.slice(1));
const wornParam = hash.get("worn");
const start: StudioStart = {
  being: hash.get("being") ?? undefined,
  tab: hash.get("tab") ?? undefined,
  slot: (hash.get("slot") as Slot | null) ?? undefined,
  back: hash.get("back") === "1",
  // worn=body:chef,hat:toque
  worn: wornParam === null ? undefined : (Object.fromEntries(wornParam.split(",").filter(Boolean).map((p) => p.split(":"))) as Worn),
};

type View = "vox" | "stream" | "character" | "crews" | "diagnostics" | "settings";

function Rail({ view, onView }: { view: View; onView: (v: View) => void }) {
  const item = (to: View, label: string, description?: string, right?: ReactNode, disabled?: boolean) => (
    <NavLink component="button" active={view === to} onClick={() => onView(to)} label={label} description={description} rightSection={right} disabled={disabled} mx="xs" style={{ borderRadius: 10 }} />
  );
  return (
    <Flex direction="column" w={232} miw={232} bg="dark.8" style={{ borderRight: "1px solid rgba(255,255,255,0.12)", minHeight: "100vh" }}>
      <Box px="md" pt="lg" pb="md">
        <Text ff="heading" fz={24} fw={700} lh={1} style={{ letterSpacing: 1 }}>
          VOX
        </Text>
        <Text size="xs" c="dimmed" mt={6}>
          Build it, script it, share it.
        </Text>
      </Box>
      {item("vox", "Vox", "Play the game")}
      {item("stream", "Stream", "Talk as a block character")}
      {item("character", "Character", "Who you are, what you wear, what you have")}
      {item("crews", "Crews", "Your friends and groups")}
      {item("crews", "Editor", "Build worlds on your desk", <Badge color="gray" variant="light" size="sm">Soon</Badge>, true)}
      <Divider my="sm" mx="md" color="rgba(255,255,255,0.12)" />
      {item("diagnostics", "Diagnostics")}
      {item("settings", "Settings")}
      <Box mt="auto" p="md" style={{ borderTop: "1px solid rgba(255,255,255,0.12)" }}>
        <Text size="sm" fw={600}>
          Sam
        </Text>
        <Text size="xs" c="dimmed">
          Signed in
        </Text>
      </Box>
    </Flex>
  );
}

function VoxPage({ tab, onTab }: { tab: string; onTab: (t: string) => void }) {
  return (
    <Tabs value={tab} onChange={(t) => t && onTab(t)}>
      <Tabs.List px="xl" pt="xs">
        <Tabs.Tab value="play" fz="sm" fw={700} tt="uppercase">
          Play
        </Tabs.Tab>
        <Tabs.Tab value="installations" fz="sm" fw={700} tt="uppercase">
          Installations
        </Tabs.Tab>
        <Tabs.Tab value="notes" fz="sm" fw={700} tt="uppercase">
          Patch notes
        </Tabs.Tab>
      </Tabs.List>
      <Tabs.Panel value="play" p="xl">
        <Paper p="xl" h={360} style={{ display: "flex", alignItems: "flex-end", background: "linear-gradient(180deg, #1b2a44, #0f1524)" }}>
          <Text c="dimmed">Play: unchanged by this redesign.</Text>
        </Paper>
      </Tabs.Panel>
      <Tabs.Panel value="installations">
        <Installations />
      </Tabs.Panel>
      <Tabs.Panel value="notes" p="xl">
        <Text c="dimmed">Patch notes: unchanged.</Text>
      </Tabs.Panel>
    </Tabs>
  );
}

function SiteFrame() {
  return (
    <Box style={{ minHeight: "100vh", background: "#070d1c" }}>
      <Group px="xl" py="sm" justify="space-between" style={{ borderBottom: "1px solid rgba(255,255,255,0.12)" }}>
        <Group gap="lg">
          <Text ff="heading" fw={700} fz="lg">
            vox.fail
          </Text>
          {["Play", "Character", "Worlds", "Crews", "Help"].map((l) => (
            <Anchor key={l} c={l === "Character" ? "amber" : "dimmed"} size="sm" fw={l === "Character" ? 700 : 400}>
              {l}
            </Anchor>
          ))}
        </Group>
        <Text size="sm" c="dimmed">
          Sam
        </Text>
      </Group>
      <Box maw={1440} mx="auto">
        <CharacterStudio frame="site" start={start} />
        <Text size="xs" c="dimmed" px="xl" pb="xl">
          vox.fail/create becomes this page (vox.fail/character, the old address kept); vox.fail/inventory sends you to its Inventory tab.
        </Text>
      </Box>
    </Box>
  );
}

function Prototype() {
  const [frame, setFrame] = useState(hash.get("frame") ?? "launcher");
  const [view, setView] = useState<View>((hash.get("view") as View | null) ?? "character");
  const [voxTab, setVoxTab] = useState(hash.get("voxtab") ?? "installations");
  return (
    <>
      <Box style={{ position: "fixed", right: 12, bottom: 12, zIndex: 100 }}>
        <Paper p={6} shadow="md" withBorder>
          <Group gap="xs">
            <Text size="xs" c="dimmed">
              Prototype
            </Text>
            <SegmentedControl size="xs" value={frame} onChange={setFrame} data={[{ value: "launcher", label: "Launcher" }, { value: "site", label: "vox.fail" }]} />
          </Group>
        </Paper>
      </Box>
      {frame === "site" ? (
        <SiteFrame />
      ) : (
        <Flex style={{ minHeight: "100vh" }}>
          <Rail view={view} onView={setView} />
          <Box style={{ flex: 1, minWidth: 0 }}>
            {view === "character" && <CharacterStudio frame="launcher" start={start} />}
            {view === "vox" && <VoxPage tab={voxTab} onTab={setVoxTab} />}
            {view !== "character" && view !== "vox" && (
              <Box p="xl">
                <Title order={3}>Unchanged</Title>
                <Text c="dimmed">This page is not part of the redesign.</Text>
              </Box>
            )}
          </Box>
        </Flex>
      )}
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <MantineProvider theme={theme} forceColorScheme="dark">
      <Prototype />
    </MantineProvider>
  </StrictMode>,
);
