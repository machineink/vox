Directory: `constraints/`

# Constraint

* [Everything from the network is untrusted](network-input-is-untrusted.md) - Treat all network data as hostile: decode with checked arithmetic, reject non-finite floats, cap sizes, and validate on the server everything a client sends.
* [No likenesses of real people, no trademarked characters](no-real-likenesses.md) - Characters and assets must be original: no real people and no trademarked characters. The owner made two exceptions, Pub and the shape of the Fastback car.
* [No poses of assaulting police](no-poses-of-assaulting-police.md) - No animation, pose or gameplay may depict anyone assaulting police. The human officers were removed on 2026-12-30; one roasted peanut in riot gear is left, with defensive clips.
* [No synthetic voices](no-synthetic-voices.md) - No synthetic voices: test and demo audio are real human recordings, and viewers are heard in their own recorded voice. Unit tests do generate some test tones.
* [Secrets stay out of the repository](secrets-stay-out-of-the-repository.md) - The repository is public: never commit secrets, keys or databases. Secrets live in environment files on servers or in Cloudflare and GitHub secret stores.
* [Settle platform rules before modelling real violent events](real-violent-events-need-platform-rules.md) - Before modelling the backlog January 6 Capitol world, settle what players do there and whether streaming it fits Twitch's and YouTube's rules on real violent events.
* [Shared code must work on wasm32](shared-code-builds-for-wasm.md) - Code shared with vox-world or vox-core also runs in the browser: no threads, blocking I/O or std::time clocks, and no unchecked arithmetic on untrusted sizes.
* [Sound effects are real CC0 recordings](real-sound-recordings.md) - Sound effects and ambience are real CC0 recordings, only trimmed, faded, looped and levelled. No synthesised sounds; each file is credited in the sounds README.
* [Stay on Bevy 0.20.1](stay-on-bevy-0-20-1.md) - The project stays on Bevy 0.20.1. Any upgrade needs the owner's say-so; the move from 0.19.1 was approved on 2026-11-27.
* [The medic's cross is green](medic-cross-is-green.md) - Medical crosses are drawn green, never red on white, because the Red Cross emblem is legally protected. Red health hearts are fine.
