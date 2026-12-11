// The desktop launcher: one button for the visitor's own system, links for the others. The
// addresses are the edge Worker's /download/<platform> (apps/edge/src/worker.ts), which sends each
// to the current launcher release's installer, so a new launcher needs no change here. Shown on the
// home page under the door, and (compact) beside a signed-in player's launch code.

import { Anchor, Button, Container, Group, Paper, SimpleGrid, Stack, Text, Title } from "@mantine/core";

/** Every release, with its checksums and the versions before it. */
export const RELEASES = "https://github.com/machineink/vox/releases";

export type Platform = "windows" | "macos" | "linux";

/** What each system is called, and the stable address of its installer. */
export const PLATFORMS: Record<Platform, { label: string; href: string; file: string }> = {
  windows: { label: "Windows", href: "/download/windows", file: "Installer (.exe), 64-bit" },
  macos: { label: "macOS", href: "/download/macos", file: "Disk image (.dmg), Apple silicon and Intel" },
  linux: { label: "Linux", href: "/download/linux", file: "AppImage, 64-bit" },
};

/** The visitor's system, from the browser's own report; undefined on a phone or an unknown one. */
export function detectPlatform(userAgent: string, platform = ""): Platform | undefined {
  const ua = `${userAgent} ${platform}`.toLowerCase();
  if (/android|iphone|ipad|ipod|mobile/.test(ua)) return undefined;
  if (ua.includes("win")) return "windows";
  if (ua.includes("mac")) return "macos";
  if (ua.includes("linux") || ua.includes("x11")) return "linux";
  return undefined;
}

function ownPlatform(): Platform | undefined {
  if (typeof navigator === "undefined") return undefined;
  return detectPlatform(navigator.userAgent, navigator.platform ?? "");
}

/**
 * A downloaded AppImage is not executable until it is marked so. On SteamOS (and most Linux desktops)
 * that is a checkbox in the file's properties; without it, opening the file does nothing.
 */
export const APPIMAGE_RUN =
  "Before opening it, mark it executable: right-click it, Properties, Permissions, Is executable (or chmod +x).";

/** The buttons: the visitor's system first and filled, the others plain. */
export function DownloadButtons({ size = "md" }: { size?: "xs" | "sm" | "md" }) {
  const own = ownPlatform();
  const order: Platform[] = own ? [own, ...(Object.keys(PLATFORMS) as Platform[]).filter((p) => p !== own)] : ["windows", "macos", "linux"];
  return (
    <Stack gap="xs">
      <Group gap="xs">
        {order.map((p) => (
          <Button key={p} component="a" href={PLATFORMS[p].href} variant={p === own ? "filled" : "default"} size={size}>
            {p === own ? `Download for ${PLATFORMS[p].label}` : PLATFORMS[p].label}
          </Button>
        ))}
      </Group>
      <Text c="moon.5" fz="xs">
        {own ? `${PLATFORMS[own].file}. ` : ""}
        {own === "linux" ? `${APPIMAGE_RUN} ` : ""}On Debian or Ubuntu, take the{" "}
        <Anchor href="/download/linux-deb" fz="xs">
          .deb package
        </Anchor>{" "}
        instead.{" "}
        <Anchor href={RELEASES} fz="xs">
          All releases and checksums
        </Anchor>
      </Text>
    </Stack>
  );
}

const STEPS: [string, string][] = [
  ["Install the launcher", "It keeps the game up to date and starts it."],
  ["Sign in", "The launcher opens this site once, so you can let it in."],
  ["Play", "Pick a profile and press Play. Everything you build is kept."],
];

export function Downloads() {
  return (
    <Container size="lg" component="section" pb={{ base: "xl", sm: 80 }} aria-labelledby="downloads-title">
      <Paper shadow="sm">
        <SimpleGrid cols={{ base: 1, md: 2 }} spacing={{ base: "lg", md: 48 }}>
          <Stack gap="sm">
            <Title order={2} fz="xl" id="downloads-title">
              Get the Vox launcher
            </Title>
            <Text c="moon.6">
              The desktop game draws further, runs faster and looks better than the browser version. The launcher
              installs it, keeps it up to date and signs you in.
            </Text>
            <DownloadButtons />
          </Stack>
          <Stack gap="md" component="ol" style={{ listStyle: "none", margin: 0, padding: 0 }}>
            {STEPS.map(([title, text], i) => (
              <Group key={title} component="li" gap="md" wrap="nowrap" align="flex-start">
                <Text className="vox-step" fw={700} aria-hidden="true">
                  {i + 1}
                </Text>
                <div>
                  <Text fw={700}>{title}</Text>
                  <Text c="moon.5" fz="sm">
                    {text}
                  </Text>
                </div>
              </Group>
            ))}
          </Stack>
        </SimpleGrid>
      </Paper>
    </Container>
  );
}
