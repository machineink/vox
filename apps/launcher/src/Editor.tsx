// The Editor page: a placeholder. The native level editor is not built; this says so plainly. The
// rail's Editor item is disabled until it is, so the page is only reached from code.

import { Badge, Box, Stack, Text, Title } from "@mantine/core";

export function Editor() {
  return (
    <Box p="xl" maw={640}>
      <Stack gap="sm">
        <Badge color="gray" variant="light" w="fit-content">
          Soon
        </Badge>
        <Title order={1} ff="heading" fz={44} fw={700} lh={1}>
          Editor
        </Title>
        <Text c="dimmed">
          Build worlds right here, on your own machine. Place blocks, wire them up, write scripts, then share the
          result. It is not ready yet. Until then, build in the game and at vox.fail/edit.
        </Text>
      </Stack>
    </Box>
  );
}
