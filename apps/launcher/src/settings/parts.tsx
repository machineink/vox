// The pieces every Settings section is built from: the section's title and subtitle, a card with
// rows (mock 3, 4 and 6), and a row with a label, a hint and its control.

import { Group, Paper, Slider, Stack, Text, Title, type MantineSize } from "@mantine/core";
import { useMediaQuery } from "@mantine/hooks";
import type { ReactNode } from "react";

/**
 * Whether the window has room for two columns of cards. The rail and the sections column take
 * 446 px, so at the default 960 px window the cards get about 500 px: one column. Two columns
 * start at 1200 px. Read at the first render in the window, so the page does not jump.
 */
export function useTwoColumns(): boolean {
  return useMediaQuery("(min-width: 1200px)", false, { getInitialValueInEffect: false });
}

/** A section's big title and its one-line subtitle. */
export function Head({ title, sub, aside }: { title: string; sub: ReactNode; aside?: ReactNode }) {
  return (
    <Group justify="space-between" align="flex-start" wrap="nowrap">
      <div>
        <Title order={1} ff="heading" fw={700} fz={32} lh={1.15} style={{ letterSpacing: -0.5 }}>
          {title}
        </Title>
        <Text size="sm" c="dimmed" mt={4}>
          {sub}
        </Text>
      </div>
      {aside}
    </Group>
  );
}

/** A card: a small uppercase title and its rows. */
export function Card({ title, aside, children }: { title?: string; aside?: ReactNode; children: ReactNode }) {
  return (
    <Paper p="md" style={{ width: "100%" }}>
      {(title || aside) && (
        <Group justify="space-between" mb="xs" wrap="nowrap">
          {title && (
            <Text size="xs" fw={700} c="dimmed" tt="uppercase" style={{ letterSpacing: 1.2 }}>
              {title}
            </Text>
          )}
          {aside}
        </Group>
      )}
      <Stack gap={0}>{children}</Stack>
    </Paper>
  );
}

/**
 * One row of a card: the label and hint on the left, the control on the right. A `stacked` row puts
 * the control under the label, for a slider in a narrow column.
 */
export function Row({
  label,
  hint,
  children,
  first,
  stacked,
}: {
  label: ReactNode;
  hint?: ReactNode;
  children?: ReactNode;
  first?: boolean;
  stacked?: boolean;
}) {
  const text = (
    <div style={{ flex: "1 1 170px", minWidth: 0 }}>
      <Text size="sm" fw={600}>
        {label}
      </Text>
      {hint && (
        <Text size="xs" c="dimmed">
          {hint}
        </Text>
      )}
    </div>
  );
  const border = first ? undefined : { borderTop: "1px solid var(--mantine-color-dark-4)" };
  if (stacked) {
    return (
      <Stack gap={6} py="sm" style={border}>
        {text}
        <Group gap="sm" wrap="nowrap">
          {children}
        </Group>
      </Stack>
    );
  }
  return (
    // a control too wide for the room goes under the label, instead of squeezing it
    <Group justify="space-between" wrap="wrap" gap="xs md" py="sm" style={border}>
      {text}
      <Group gap="sm" wrap="nowrap" ml="auto">
        {children}
      </Group>
    </Group>
  );
}

/** A slider with its value written beside it. The value is the file's, even outside the slider's range. */
export function SliderValue({
  value,
  min,
  max,
  step,
  onChange,
  show,
  label,
  w = 180,
  size,
}: {
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (v: number) => void;
  show: string;
  label: string;
  w?: number;
  size?: MantineSize;
}) {
  return (
    <>
      <Slider
        aria-label={label}
        w={w}
        size={size}
        min={min}
        max={max}
        step={step}
        value={Math.min(max, Math.max(min, value))}
        onChange={onChange}
        label={null}
      />
      <Text size="sm" c="dimmed" miw={84} ta="right" style={{ whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" }}>
        {show}
      </Text>
    </>
  );
}
