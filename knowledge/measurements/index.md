Directory: `measurements/`

# Audit

* [Audit of 2026-11-28](audit-2026-11-28.md) - Code-read audit of the 0.2 branch covering engineering practice, gameplay, graphics and the editor; the test gate, money bugs and lighting are since fixed, token audience is not.
* [Audit of 2026-12-05](audit-2026-12-05.md) - Follow-up audit at release 0.4.3 on code practice, the look of the world and what vox.pet would need; lighting and file splits are since done, supply-chain checks are not.
* [Engine and rendering audit of 2026-12-19](audit-2026-12-19.md) - Audit of engine and renderer for a top-down MORPG, with 28 ranked items; most top-down and combat, item and quest work is built, several rendering and authoring items are not.

# Measurement

* [Frame times in the view from above](topdown-frame-times.md) - Frame times for the view from above on a Radeon 890M: Home fell from 28.1 ms on 2026-12-19 to about 9 ms after the top-down profile, with unexplained slow runs near 16 ms.
* [Player capacity with bots](player-capacity.md) - Bot load tests of 2026-12-20 and 2026-12-23 put 100 players in one world on one machine with none dropped; production hardware, real networks and real clients are unmeasured.
* [Walk gate results](walk-gate-results.md) - How far the server's walk drifted from the real client's, by release: 2.93 m before 0.9.0, mostly under 0.05 m at 0.9.0, and 0.0000 m in 10 scripted runs at 0.9.2.
