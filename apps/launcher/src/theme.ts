// Mantine, dressed as the game's menus (crates/vox-world/src/menu/theme.rs, and the site's restyle):
// night navy ground, one amber accent for the action and the chosen thing, ember for errors only.
// The fonts are bundled (fonts.css, copied by build.ts); the launcher loads nothing from the network.

import { createTheme, type MantineColorsTuple } from "@mantine/core";
import "./fonts.css";

// amber (#ffb547) at index 6, lighter above, deeper below. Text on it is dark (launcher.css).
const amber: MantineColorsTuple = [
  "#fff7e6",
  "#ffecc7",
  "#ffe0a3",
  "#ffd27a",
  "#ffc560",
  "#ffbd52",
  "#ffb547",
  "#e8a03a",
  "#c98424",
  "#9c6414",
];

// ember (#b3402a): errors only
const ember: MantineColorsTuple = [
  "#fdf0ed",
  "#f6dcd5",
  "#ecb5a8",
  "#e18b78",
  "#d8684f",
  "#d25236",
  "#b3402a",
  "#9d3724",
  "#8a301f",
  "#742718",
];

// the night: 0 is the text (#edf2f7), 2 the quiet text (#a8b5c7), 4 the lines (white at about 12%
// over the navy), 6 the cards, 7 the ground (#070d1c), 8 the panels (#080d1c). Mantine's dark
// scheme reads these indexes.
const dark: MantineColorsTuple = [
  "#edf2f7",
  "#d3dbe6",
  "#a8b5c7",
  "#7f8da3",
  "#2a3143",
  "#343c50",
  "#0f1524",
  "#070d1c",
  "#080d1c",
  "#050913",
];

export const theme = createTheme({
  primaryColor: "amber",
  primaryShade: { light: 6, dark: 6 },
  colors: { amber, ember, dark },
  black: "#070d1c",
  white: "#edf2f7",
  fontFamily: "Inter, sans-serif",
  headings: { fontFamily: "'Space Grotesk', Inter, sans-serif", fontWeight: "700" },
  defaultRadius: "md",
  radius: { md: "10px", lg: "18px" },
  cursorType: "pointer",
  components: {
    Paper: {
      defaultProps: { radius: "lg", p: "xl", withBorder: true },
      styles: { root: { background: "var(--mantine-color-dark-6)", borderColor: "rgba(255,255,255,0.12)" } },
    },
    Alert: { defaultProps: { variant: "light", radius: "lg" } },
    SegmentedControl: { defaultProps: { color: "amber" } },
  },
});
