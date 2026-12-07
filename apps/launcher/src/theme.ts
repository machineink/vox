// Mantine, dressed as the Void (the same colours as the site, on the dark ground of the launcher's
// mocks): slate surfaces, pale text, the gate blue for the one action, ember for errors only.
// The fonts are bundled (fonts.css, copied by build.ts); the launcher loads nothing from the network.

import { createTheme, type MantineColorsTuple } from "@mantine/core";
import "./fonts.css";

// the gate blue (#3a3fb0) at index 6, lighter above, deeper below
const gate: MantineColorsTuple = [
  "#eef0fb",
  "#dadcf4",
  "#b3b6e8",
  "#898ddc",
  "#666bd2",
  "#5056cb",
  "#3a3fb0",
  "#30359a",
  "#2a2e8a",
  "#1f2370",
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

// the launcher's dark ground, from the mocks' base.css: 0 is the text, 2 the dimmed text, 4 the
// lines, 6 the panels, 7 the page, 8 the rail. Mantine's dark scheme reads these indexes.
const dark: MantineColorsTuple = [
  "#e9edf4",
  "#c9d0de",
  "#8b96ae",
  "#6f7c9a",
  "#343b4f",
  "#2b3144",
  "#232838",
  "#1b1f2b",
  "#141722",
  "#0c0e15",
];

export const theme = createTheme({
  primaryColor: "gate",
  // the mocks' buttons are the gate at shade 5 on the dark ground
  primaryShade: { light: 6, dark: 5 },
  colors: { gate, ember, dark },
  black: "#141722",
  white: "#fbfcfe",
  fontFamily: "Barlow, sans-serif",
  headings: { fontFamily: "Bebas, sans-serif", fontWeight: "400" },
  defaultRadius: "md",
  radius: { md: "10px", lg: "18px" },
  cursorType: "pointer",
  components: {
    Paper: { defaultProps: { radius: "lg", p: "xl", withBorder: true }, styles: { root: { background: "var(--mantine-color-dark-6)" } } },
    Alert: { defaultProps: { variant: "light" } },
  },
});
