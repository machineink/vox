# Menus: the new look, and which UI toolkit draws it

Status: first slice built (the theme, the title screen, the pause menu, Worlds). The owner approved the
menu mock-up on 2026-12-15 (four screens: title, pause, Worlds, settings) and asked for it in the game,
with every UI toolkit considered.

## The look

- Dark navy panels (`#070d1c` behind, cards a shade lighter), one amber accent (`#ffb547`) for focus and
  for what is chosen, quiet grey-blue for notes.
- Space Grotesk (SemiBold, Bold) for titles and choices, Inter (Medium, SemiBold) for running text. Both
  are OFL, static instances from Google Fonts, in `assets/fonts/` (see its README). The HUD keeps Barlow
  and Bebas Neue for now.
- Choices in a list (title, pause) show no box until they have focus; focus is an amber edge over a faint
  amber fill. Buttons elsewhere keep a faint box.
- Button hints along the bottom of every screen, for the device in use (`input::hints`), as before.

Code: `crates/vox-world/src/menu/theme.rs` (colours, faces, card, tag, logo) and
`crates/vox-world/src/menu/scenes.rs` (the screens laid out on the whole window).

## Screens

| Screen | What it is | State |
| --- | --- | --- |
| Title | The desktop game's front page, once, when you are first in a world: the logo, Continue (with the place you are in), Worlds, Settings, Controls, Quit; your name and whether you are signed in; over a drawn blocky dusk landscape (UI blocks, no image file) | built |
| Pause | A side panel over the dimmed world: the place's name and hour, the old pause choices (plus Worlds), and cards for the time and who else is here | built |
| Worlds | The planets as cards (Home, Tempest, Ember, Lumen, Moon, Orbit); the focused one's page: what it is, block size, ground, the way in | built; choosing a card travels there (from Limbo, once the respawn wait is over, it is where you spawn) |
| Settings | Tabs (Controls, Settings, Graphics) and the rows in the new look; the chosen option in amber | built |
| Emotes | The wheel's eight places down the side, and every emote the character has, a group at a time ([socials.md](socials.md)) | built |
| Graphics | Detail (Standard, High, Handheld), window mode, frame limit, brightness, the studio intro; written to `settings.toml`, taking effect at the next start; desktop only | built |

Travel from the menu (the owner's choice, 2026-12-16): choosing a planet's card sends
`ToServer::GoWorld { name }`. The world checks the player is alive, not in a dungeon (a world with an
objective) and, in Limbo, past the respawn wait (so a card is where you spawn; docs/design/waypoints.md,
"Choosing where to spawn"), then sends them on as a doorway would, by ticket when signed in, to the
arrival of that planet's doorway on Orbit (`vox_core::travel::PLANET_WAYS`). The menu is a shortcut,
not a new way in: the doorways still work, and arrivals are the same.

The words on every screen are plain, short and confident (the owner's rule, 2026-12-16). The title's
tagline is "Build it, script it, share it."

The title is not shown in the browser (a link drops you straight in), when watching, or in measurement
runs and pictures (`VOX_SCREENSHOT`); `VOX_SCREENSHOT_MENU=title`, `worlds` or `graphics` opens it for a picture.

## Toolkits considered (2026-12-16)

Versions are the newest on crates.io that day, with the Bevy each needs.

| Toolkit | Newest | Bevy | Fit |
| --- | --- | --- | --- |
| bevy_ui (built in) with `bevy_ui_widgets` / `bevy_feathers` | 0.20.1 | 0.20 | **Chosen.** Already draws every menu and the HUD; directional navigation for the d-pad, picking for the mouse, gradients, rounded borders, works in wasm. No new dependency. Feathers' widgets are editor-styled; we keep our own |
| bevy_flair (CSS stylesheets for bevy_ui) | 0.9.0 | 0.20 | Good second step: the mock-up's CSS could move nearly as written, with hover and focus transitions. Adds a dependency; worth it once the screens settle |
| bevy_hui (HTML-like templates for bevy_ui) | 0.8.0 | 0.20 | Markup files with hot reload; another template language to learn, little gain over code for a few screens |
| bevy_egui | 0.43.2 | 0.20 | Immediate mode; right for editor and debug panels (bevy-ecosystem.md), wrong look and no d-pad navigation for players |
| bevy_lunex | 0.7.0 | 0.19 | Game-menu oriented, but not on 0.20 yet |
| haalka | 0.7.1 | 0.18 | Signals-based, behind on Bevy |
| bevy_cobweb_ui | 0.22.2 | 0.17 | Behind on Bevy |
| sickle_ui, bevy_quill, bevy_iced, woodpecker_ui | 2024-2025 | older | Unmaintained or archived |
| A web view over the game (HTML as is) | | | Pixel-exact to the mock-up, but a browser engine in the desktop build, no wasm story, and input focus fights with the game. No |

## Next

1. The launcher in the same look (Space Grotesk and Inter, navy and amber).
2. The HUD's faces moved to the new pair, if the owner wants the whole game in it.
3. bevy_flair, if the screens are styled often enough to want stylesheets.
