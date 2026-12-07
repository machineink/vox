// The Vox game's page: a large title over the game's panels. Play (Play.tsx) installs and starts
// the game as it always has; Installations (Profiles.tsx) and Packs (Packs.tsx) are the same
// panels as before. The tabs are kept mounted so the game's output and the install's progress
// survive a change of tab.

import { Box, Tabs, Text, Title } from "@mantine/core";
import { useState, type Dispatch, type SetStateAction } from "react";
import type { PackInfo, Profiles as Book } from "./api";
import { Packs } from "./Packs";
import { Play } from "./Play";
import { Profiles } from "./Profiles";

interface Props {
  signedIn: boolean;
  locked: boolean;
  book: Book | null;
  packs: PackInfo[];
  protocol: number | null;
  running: boolean;
  onSelect: (id: string) => void;
  onProtocol: (protocol: number | null) => void;
  onRunning: (running: boolean) => void;
  onBook: Dispatch<SetStateAction<Book | null>>;
  onPacks: Dispatch<SetStateAction<PackInfo[]>>;
  onError: (message: string | null) => void;
}

export function VoxPage({
  signedIn,
  locked,
  book,
  packs,
  protocol,
  running,
  onSelect,
  onProtocol,
  onRunning,
  onBook,
  onPacks,
  onError,
}: Props) {
  const [tab, setTab] = useState<string | null>("play");

  return (
    <Box>
      <Box
        mb="lg"
        p="xl"
        style={{
          borderRadius: 18,
          background: "linear-gradient(180deg, rgba(20,23,34,0.05) 30%, rgba(20,23,34,0.92) 100%), #232838",
        }}
      >
        <Title order={1} ff="heading" fz={64} lh={0.9} style={{ letterSpacing: 2 }}>
          Vox
        </Title>
        <Text c="dimmed">Build together on a shared planet</Text>
      </Box>

      <Tabs value={tab} onChange={setTab} keepMounted>
        <Tabs.List mb="md">
          <Tabs.Tab value="play">Play</Tabs.Tab>
          <Tabs.Tab value="installations">Installations</Tabs.Tab>
          <Tabs.Tab value="packs">Packs</Tabs.Tab>
        </Tabs.List>
        {/* Kept mounted: the Play panel holds the game's output and the install's progress. */}
        <Tabs.Panel value="play">
          <Play
            signedIn={signedIn}
            locked={locked}
            book={book}
            packs={packs}
            onSelect={onSelect}
            onProtocol={onProtocol}
            onRunning={onRunning}
          />
        </Tabs.Panel>
        <Tabs.Panel value="installations">
          {book && <Profiles book={book} packs={packs} protocol={protocol} running={running} onBook={onBook} onError={onError} />}
        </Tabs.Panel>
        <Tabs.Panel value="packs">
          <Packs packs={packs} protocol={protocol} running={running} onPacks={onPacks} onBook={onBook} onError={onError} />
        </Tabs.Panel>
      </Tabs>
    </Box>
  );
}
