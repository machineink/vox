// The inner pages' frame: the wordmark and the row of places across the top, then the page.

import { Container, Group, Stack, Text, Title } from "@mantine/core";
import type { ReactNode } from "react";
import { Wordmark } from "./Wordmark";

// [where it goes, what it says, the path that marks it as the current page]
const PLACES: [string, string, string][] = [
  ["/", "Home", "/"],
  ["/create", "Character", "/create"],
  ["/inventory", "Inventory", "/inventory"],
  ["/friends", "Friends and raids", "/friends"],
  ["/edit", "Level editor", "/edit"],
  ["/help", "Help", "/help"],
];

export function Nav() {
  const here = typeof location === "undefined" ? "" : location.pathname;
  return (
    <Group component="nav" aria-label="Vox" gap={4}>
      {PLACES.map(([href, label, path]) => (
        <a key={href} href={href} className="vox-nav-item" aria-current={here === path ? "page" : undefined}>
          {label}
        </a>
      ))}
    </Group>
  );
}

export function Page({
  title,
  intro,
  children,
  size = "xl",
}: {
  title?: string;
  intro?: ReactNode;
  children: ReactNode;
  size?: string;
}) {
  return (
    <Container size={size} py="lg" component="main">
      {/* the inner pages read over the night, so it sits a little further back */}
      <div className="vox-void-dim" aria-hidden="true" />
      <Group justify="space-between" mb="xl" wrap="wrap" gap="md">
        <Wordmark small />
        <Nav />
      </Group>
      <Stack gap="lg">
        {title && <Title order={1}>{title}</Title>}
        {intro && (
          <Text c="moon.5" maw={760}>
            {intro}
          </Text>
        )}
        {children}
      </Stack>
    </Container>
  );
}
