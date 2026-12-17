// The Vox game's page (mock 1): tabs across the top, then the page for the tab. Play (Play.tsx) is
// the hero picture, the news panel and the bottom bar with PLAY; Character (Character.tsx) is the
// character editor and its new-character wizard; Installations (Profiles.tsx) and
// Collections (Collections.tsx) are the same panels as before; Wardrobe (Wardrobe.tsx) is who you are and what you wear, in six places; Patch notes (PatchNotes.tsx) shows the release
// notes for the version the channel offers. Worlds comes in a later bead. The tabs are kept
// mounted so the game's output and the install's progress survive a change of tab. Above the tabs,
// a note lists the installations whose graphics the move did not take, until the player dismisses it.

import { Alert, Tabs, Text } from "@mantine/core";
import { useState, type Dispatch, type SetStateAction } from "react";
import { dismissNotMoved, type PackInfo, type Profiles as Book } from "./api";
import { Character } from "./Character";
import { Collections } from "./Collections";
import { PatchNotes } from "./PatchNotes";
import { Play } from "./Play";
import { Profiles } from "./Profiles";
import { Wardrobe } from "./Wardrobe";

interface Props {
  signedIn: boolean;
  locked: boolean;
  /** Starts the sign-in (the Play page's Sign in button). */
  onSignIn: () => void;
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
  /** Opens Settings · Graphics & detail. */
  onGraphics: () => void;
  /** Steam mode: no channel is offered. */
  steamMode?: boolean;
}

export function VoxPage({
  signedIn,
  locked,
  onSignIn,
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
  onGraphics,
  steamMode = false,
}: Props) {
  const [tab, setTab] = useState<string | null>("play");
  // The version the channel offers, for the Patch notes tab (null: the newest release).
  const [version, setVersion] = useState<string | null>(null);
  const notMoved = book?.not_moved ?? [];

  function dismiss() {
    onError(null);
    dismissNotMoved()
      .then(onBook)
      .catch((e: unknown) => onError(String(e)));
  }

  return (
    <>
      {notMoved.length > 0 && (
        <Alert color="amber" title="Graphics not moved" withCloseButton closeButtonLabel="Dismiss this note" onClose={dismiss} mx="xl" mt="md">
          <Text size="sm">
            These installations had graphics of their own, but their game folder holds other graphics (its own, or those of
            another installation that uses it), so they share that folder's now: {notMoved.join(", ")}. Change them in
            Settings · Graphics & detail.
          </Text>
        </Alert>
      )}
      <Tabs value={tab} onChange={setTab} keepMounted>
        <Tabs.List px="xl" pt="xs">
          <Tabs.Tab value="play" fz="sm" fw={700} tt="uppercase">
            Play
          </Tabs.Tab>
          <Tabs.Tab value="character" fz="sm" fw={700} tt="uppercase">
            Character
          </Tabs.Tab>
          <Tabs.Tab value="wardrobe" fz="sm" fw={700} tt="uppercase">
            Wardrobe
          </Tabs.Tab>
          <Tabs.Tab value="installations" fz="sm" fw={700} tt="uppercase">
            Installations
          </Tabs.Tab>
          <Tabs.Tab value="packs" fz="sm" fw={700} tt="uppercase">
            Collections
          </Tabs.Tab>
          <Tabs.Tab value="notes" fz="sm" fw={700} tt="uppercase">
            Patch notes
          </Tabs.Tab>
        </Tabs.List>
        {/* Kept mounted: the Play panel holds the game's output and the install's progress. */}
        <Tabs.Panel value="play">
          <Play
            signedIn={signedIn}
            locked={locked}
            onSignIn={onSignIn}
            book={book}
            packs={packs}
            onSelect={onSelect}
            onProtocol={onProtocol}
            onRunning={onRunning}
            onVersion={setVersion}
            onNotes={() => setTab("notes")}
          />
        </Tabs.Panel>
        <Tabs.Panel value="character">
          <Character signedIn={signedIn} locked={locked} onSignIn={onSignIn} active={tab === "character"} onError={onError} />
        </Tabs.Panel>
        <Tabs.Panel value="wardrobe">
          <Wardrobe signedIn={signedIn} locked={locked} onSignIn={onSignIn} active={tab === "wardrobe"} onError={onError} />
        </Tabs.Panel>
        <Tabs.Panel value="installations" p="xl">
          {book && (
            <Profiles book={book} packs={packs} protocol={protocol} running={running} onBook={onBook} onError={onError} onGraphics={onGraphics} steamMode={steamMode} />
          )}
        </Tabs.Panel>
        <Tabs.Panel value="packs" p="xl">
          <Collections packs={packs} protocol={protocol} running={running} onPacks={onPacks} onBook={onBook} onError={onError} active={tab === "packs"} />
        </Tabs.Panel>
        <Tabs.Panel value="notes">
          <PatchNotes version={version} active={tab === "notes"} />
        </Tabs.Panel>
      </Tabs>
    </>
  );
}
