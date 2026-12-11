// A question before something that cannot be undone (deleting an installation, removing a friend):
// a dialog with what will happen, Cancel, and the action's own word on a red button. Cancel has the
// focus when it opens, so Enter or the controller's A does not confirm by accident; Escape and B
// close it (App.tsx sends Escape to an open dialog).

import { Button, Group, Modal, Stack, Text } from "@mantine/core";
import type { ReactNode } from "react";

interface Props {
  opened: boolean;
  title: string;
  /** What happens if the player goes on. */
  children: ReactNode;
  /** The red button's word: "Delete", "Remove". */
  confirm: string;
  onConfirm: () => void;
  onCancel: () => void;
}

export function Confirm({ opened, title, children, confirm, onConfirm, onCancel }: Props) {
  return (
    <Modal opened={opened} onClose={onCancel} title={title} centered size="sm">
      <Stack gap="md">
        <Text size="sm">{children}</Text>
        <Group justify="flex-end">
          <Button variant="default" onClick={onCancel} data-autofocus>
            Cancel
          </Button>
          <Button color="red" onClick={onConfirm}>
            {confirm}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
