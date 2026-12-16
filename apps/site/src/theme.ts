// Mantine, dressed as the game's menus (the 2026-12 title, pause, worlds and settings mock-ups):
// a deep navy night, pale text, one colour that acts (amber), ember for errors only, Space
// Grotesk for headings and Inter for everything else.

import { createTheme, type MantineColorsTuple } from "@mantine/core";

// amber (#ffb547) at index 5, the menus' accent; dark text sits on it (autoContrast)
const amber: MantineColorsTuple = [
  "#fff7e6",
  "#ffecc6",
  "#ffdc96",
  "#ffcd6e",
  "#ffc057",
  "#ffb547",
  "#f0a232",
  "#d48a1f",
  "#b07116",
  "#8a570f",
];

// ember (#e0674e on the dark ground): errors only
const ember: MantineColorsTuple = [
  "#fdf0ed",
  "#f8d6cd",
  "#f0ad9c",
  "#e8846c",
  "#e0674e",
  "#d8553a",
  "#b8452d",
  "#9d3724",
  "#8a301f",
  "#742718",
];

// moon: the quiet greys and pale text, dark to light, so c="moon.5" is the dimmed text,
// moon.9 the brightest, moon.1 a sunken surface and moon.2 a line
const moon: MantineColorsTuple = [
  "#0b1428",
  "#121c35",
  "#26324d",
  "#3a4766",
  "#6f7c9a",
  "#a9b4c8",
  "#b8c2d6",
  "#d5dcea",
  "#e6ebf3",
  "#f4f6fa",
];

// the night the pages sit on: Mantine's dark scheme reads 0 as text, 2 dimmed, 4 lines,
// 5 hover, 6 inputs, 7 the body, 8 and 9 the deeper surfaces
const dark: MantineColorsTuple = [
  "#eef2f8",
  "#d5dcea",
  "#a9b4c8",
  "#7d89a3",
  "#2a3654",
  "#1c2744",
  "#121c35",
  "#070d1c",
  "#050a16",
  "#03060f",
];

export const theme = createTheme({
  primaryColor: "amber",
  primaryShade: { light: 6, dark: 5 },
  autoContrast: true,
  luminanceThreshold: 0.4,
  colors: { amber, ember, moon, dark },
  black: "#070d1c",
  white: "#eef2f8",
  fontFamily: '"Inter", system-ui, sans-serif',
  headings: { fontFamily: '"Space Grotesk", "Inter", system-ui, sans-serif', fontWeight: "600" },
  defaultRadius: "md",
  radius: { md: "10px", lg: "16px" },
  cursorType: "pointer",
  components: {
    Paper: { defaultProps: { radius: "lg", p: "xl", withBorder: true, className: "vox-slab" } },
    Alert: { defaultProps: { variant: "light" } },
  },
});
