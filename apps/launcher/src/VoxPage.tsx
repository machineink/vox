// The Vox game's page (mock 1): tabs across the top, then the page for the tab. Play (Play.tsx) is
// the hero picture, the news panel and the bottom bar with PLAY; Installations (Profiles.tsx) and
// Packs (Packs.tsx) are the same panels as before. Worlds comes in a later bead. The tabs are kept
// mounted so the game's output and the install's progress survive a change of tab.

import { Tabs, Text } from "@mantine/core";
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
    <Tabs value={tab} onChange={setTab} keepMounted>
      <Tabs.List px="xl" pt="xs">
        <Tabs.Tab value="play" fz="sm" fw={700} tt="uppercase">
          Play
        </Tabs.Tab>
        <Tabs.Tab value="installations" fz="sm" fw={700} tt="uppercase">
          Installations
        </Tabs.Tab>
        <Tabs.Tab value="packs" fz="sm" fw={700} tt="uppercase">
          Packs
        </Tabs.Tab>
        <Tabs.Tab value="patch-notes" fz="sm" fw={700} tt="uppercase">
          Patch notes
        </Tabs.Tab>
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
      <Tabs.Panel value="installations" p="xl">
        {book && <Profiles book={book} packs={packs} protocol={protocol} running={running} onBook={onBook} onError={onError} />}
      </Tabs.Panel>
      <Tabs.Panel value="packs" p="xl">
        <Packs packs={packs} protocol={protocol} running={running} onPacks={onPacks} onBook={onBook} onError={onError} />
      </Tabs.Panel>
      <Tabs.Panel value="patch-notes" p="xl">
        <Text size="sm" c="dimmed">
          The release notes are not in the launcher yet.
        </Text>
      </Tabs.Panel>
    </Tabs>
  );
}
