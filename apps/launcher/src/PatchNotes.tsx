// The Vox page's Patch notes tab: the release notes for the version the selected installation's
// channel offers (the newest game release under Steam, or when the channel could not be read).
// Rust reads them from GitHub and keeps the last ones (notes.rs), so a launcher without a network
// still shows them, marked as such; with nothing kept, the tab says so and offers Retry. Each
// section is focusable, so the controller's d-pad steps through the notes and scrolls them.

import { Alert, Anchor, Box, Button, Code, Group, List, Loader, Paper, Stack, Text, Title } from "@mantine/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { openReleasePage, releaseNotes, type ReleaseNotes } from "./api";
import { notesByline, sections, type Block, type Span } from "./notes";

interface Props {
  /** The version to show (the channel's), or null for the newest game release. */
  version: string | null;
  /** Whether the tab is shown: the notes are read the first time it is, and when the version changes. */
  active: boolean;
}

export function PatchNotes({ version, active }: Props) {
  const [notes, setNotes] = useState<ReleaseNotes | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  // The version the notes on screen (or being read) are for; undefined before the first read.
  const asked = useRef<string | null | undefined>(undefined);

  const load = useCallback(async (want: string | null) => {
    asked.current = want;
    setLoading(true);
    setError(null);
    try {
      const got = await releaseNotes(want);
      if (asked.current === want) setNotes(got);
    } catch (e) {
      if (asked.current === want) {
        setNotes(null);
        setError(String(e));
      }
    } finally {
      if (asked.current === want) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (active && asked.current !== version) void load(version);
  }, [active, version, load]);

  const open = (tag: string) => void openReleasePage(tag).catch((e: unknown) => setError(String(e)));

  // Nothing asked for yet (the tab was not opened): nothing to show.
  if (!notes && !error && !loading) return null;

  if (loading && !notes) {
    return (
      <Group gap="sm" p="xl">
        <Loader size="sm" />
        <Text size="sm" c="dimmed">
          Reading the release notes…
        </Text>
      </Group>
    );
  }

  if (!notes) {
    return (
      <Stack p="xl" gap="sm">
        <Alert color="ember" title="The release notes could not be read">
          {error} The notes are read from GitHub; check the connection and try again.
        </Alert>
        <Group>
          <Button variant="default" onClick={() => void load(version)} loading={loading}>
            Retry
          </Button>
        </Group>
      </Stack>
    );
  }

  const parts = sections(notes.text);
  const byline = notesByline(notes.published, notes.offline, notes.fetched);
  return (
    <Stack p="xl" gap="lg" maw={820}>
      <Group justify="space-between" align="flex-end" wrap="nowrap">
        <Box style={{ minWidth: 0 }}>
          <Title order={1} ff="heading" fw={700} fz={32} lh={1.15} style={{ letterSpacing: -0.5 }}>
            {notes.name}
          </Title>
          {byline && (
            <Text size="sm" mt={4} c={notes.offline ? "ember" : "dimmed"}>
              {byline}
            </Text>
          )}
        </Box>
        <Group gap="xs" wrap="nowrap" style={{ flex: "none" }}>
          {notes.offline && (
            <Button size="xs" variant="default" onClick={() => void load(version)} loading={loading}>
              Retry
            </Button>
          )}
          <Button size="xs" variant="default" onClick={() => open(notes.tag)}>
            Open on GitHub
          </Button>
        </Group>
      </Group>
      {error && notes && (
        <Alert color="ember" withCloseButton closeButtonLabel="Dismiss" onClose={() => setError(null)}>
          {error}
        </Alert>
      )}
      {parts.length === 0 && (
        <Text size="sm" c="dimmed">
          This release has no notes. <Anchor component="button" type="button" size="sm" onClick={() => open(notes.tag)}>See it on GitHub</Anchor>.
        </Text>
      )}
      {parts.map((part, i) => (
        // Focusable, so the pad's d-pad stops on each part and brings it into view.
        <Paper key={i} tabIndex={0} aria-label={part.title ?? "Summary"} p="md">
          <Stack gap="xs">
            {part.title && (
              <Text component="h3" size="xs" fw={700} c="dimmed" tt="uppercase" m={0} style={{ letterSpacing: 1.2 }}>
                {part.title}
              </Text>
            )}
            {part.blocks.map((block, j) => (
              <NotesBlock key={j} block={block} />
            ))}
          </Stack>
        </Paper>
      ))}
    </Stack>
  );
}

function NotesBlock({ block }: { block: Block }) {
  switch (block.kind) {
    case "heading":
      return (
        <Text fw={700} size="sm" mt={4} ff="heading">
          <Spans spans={block.spans} />
        </Text>
      );
    case "paragraph":
      return (
        <Text size="sm">
          <Spans spans={block.spans} />
        </Text>
      );
    case "list":
      return (
        <List size="sm" spacing={4}>
          {block.items.map((item, k) => (
            <List.Item key={k} ml={item.depth * 20}>
              <Spans spans={item.spans} />
            </List.Item>
          ))}
        </List>
      );
  }
}

function Spans({ spans }: { spans: Span[] }) {
  return (
    <>
      {spans.map((s, i) =>
        s.code ? (
          <Code key={i}>{s.text}</Code>
        ) : s.bold ? (
          <Text key={i} span fw={700} inherit>
            {s.text}
          </Text>
        ) : (
          <span key={i}>{s.text}</span>
        ),
      )}
    </>
  );
}
