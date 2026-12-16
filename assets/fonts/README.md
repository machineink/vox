# Fonts

The fonts the game draws its text and icons with. Each file's sha256 is of the file as it is in the
repository. The licence text for a font sits next to it.

| File | What it is | Licence | sha256 | Used for |
| --- | --- | --- | --- | --- |
| `BarlowSemiCondensed-SemiBold.ttf` | Barlow Semi Condensed, SemiBold (google/fonts, `ofl/barlowsemicondensed/`) | OFL-1.1 (`BarlowSemiCondensed-OFL.txt`) | `bd299f4bc5b44d30be8d42e9bad3a5df7d66af1cd55d0ed72a8b8916360a1424` | `HintStyle.font`: the HUD, menus and button hints (`crates/vox-world/src/input/hints.rs`) |
| `BarlowSemiCondensed-Bold.ttf` | Barlow Semi Condensed, Bold (google/fonts, `ofl/barlowsemicondensed/`) | OFL-1.1 (`BarlowSemiCondensed-OFL.txt`) | `5bd6757e459a110da81b44532f0f43058e2dab2401688abca84f2fdbde193cbb` | `HintStyle.bold`: where a line needs emphasis |
| `BebasNeue-Regular.ttf` | Bebas Neue, Regular (google/fonts, `ofl/bebasneue/`) | OFL-1.1 (`BebasNeue-OFL.txt`) | `08e4623805102d819f58601e46e345648846075e363b2ceb23313c2d1c83ec73` | `HintStyle.title`: menu titles and the block name above the hotbar |
| `MaterialSymbolsRounded-Filled.ttf` | Material Symbols Rounded, instanced at FILL 1, GRAD 0, opsz 24, wght 500 and subset to the codepoints of its source (google/material-design-icons, `variablefont/`) | Apache-2.0 (`MaterialSymbols-LICENSE.txt`) | `c36304eaf39ce9e0b18a0a82eb7f3d7854454635dc88c6abad16152cc39307db` | `HintStyle.icons`, drawn by codepoint (`crates/vox-world/src/icons.rs`) |
| `SpaceGrotesk-SemiBold.ttf` | Space Grotesk, SemiBold (static instance served by Google Fonts) | OFL-1.1 (`SpaceGrotesk-OFL.txt`) | `6c0346b8d297ebdc225832833e03e884a26ad99d265ecd3924d46e1ba285ea87` | `HintStyle.menu.heading`: menu choices and card titles (`crates/vox-world/src/menu/theme.rs`) |
| `SpaceGrotesk-Bold.ttf` | Space Grotesk, Bold (static instance served by Google Fonts) | OFL-1.1 (`SpaceGrotesk-OFL.txt`) | `3e756954468ff1cb302dae0414262e72f76a67d87bef3fa1f3226cd0fb9b2d85` | `HintStyle.menu.display`: menu titles and the logo |
| `Inter-Medium.ttf` | Inter, Medium (static instance served by Google Fonts) | OFL-1.1 (`Inter-OFL.txt`) | `8c883f63b2c4157d997319f2c8bc6995ed4357ef371940d31ca159004a4aae63` | `HintStyle.menu.body`: menu text |
| `Inter-SemiBold.ttf` | Inter, SemiBold (static instance served by Google Fonts) | OFL-1.1 (`Inter-OFL.txt`) | `e7a1aaf7eda9f2fad4131725fa556265ec75ca7b2d756260173a040363e8d4f7` | `HintStyle.menu.strong`: menu labels and emphasis |
| `PressStart2P-Regular.ttf` | Press Start 2P (google/fonts, `ofl/pressstart2p/`) | OFL-1.1 (`PressStart2P-OFL.txt`) | `034c77f1f05ec89421e4a63f0e3a4ca1ecf852cc6d2bf611f126f275728e017d` | Vox Avatar's pixel text. The game's text no longer uses it. |

## Sources

- Barlow, Bebas Neue and Press Start 2P: the google/fonts repository, `ofl/<family>/`. The licence files
  are the ones shipped with each font.
- Space Grotesk and Inter: the static instances Google Fonts serves for weights 600/700 and 500/600
  (`fonts.googleapis.com/css2`, fetched 2026-12-16); the licences are google/fonts' `ofl/spacegrotesk/OFL.txt`
  and `ofl/inter/OFL.txt`.
- Material Symbols Rounded: `tools/assets/build_icons.py` fetches the variable font and its `.codepoints`
  file from `https://raw.githubusercontent.com/google/material-design-icons/master/variablefont/`, checks
  their sha256 against the script (`SOURCE_SHA256`), instances and subsets them, and writes the file here.
  The licence is the repository's `LICENSE`, copied to `MaterialSymbols-LICENSE.txt`. The fetched files
  are cached under `build/fonts/` and are not committed.

## Checks

`python3 tools/assets/build_icons.py --check` (offline) confirms the Material Symbols file, its licence
and the icon list (`crates/vox-world/testdata/material_symbols.txt`) match what the script records, and
that every icon in the list is in the font's cmap.

## Packing

`tools/assets/pack_official.sh` lower-cases font names in the pack (`fonts/barlowsemicondensed-semibold.ttf`),
because pack paths must be lower-case. The repository names above are unchanged.
