# Combat: one core, real time and turn-based, four styles (combat core built in M1; the rest proposed)

Status: proposed, 2026-12-19. Part B (the combat core) is built in M1, see [As built](#as-built-m1-part-b); the
rest stays proposed. Related: [ADR 0023](../decisions/0023-engine-realms-and-identity.md)
(rulesets are per realm), [campaigns-and-quests.md](campaigns-and-quests.md),
[health.md](health.md) (as built), [ai-navigation.md](ai-navigation.md) (agents and brains).

## 1. What existed before M1

- `crates/vox-core/src/health.rs`: half-hearts (max 20), falls, heat, breath, regeneration; on only
  where a world says `"damage": true`. Server: `bins/vox-server/src/world/health.rs`. Death sends the
  player to Limbo.
- Luau `vox.players.damage` and `heal`; the law verb `harm` refuses damage in a zone.
- Agents: behaviour trees with one `strike` node (`crates/vox-core/src/brain.rs:484`), no health.
- No hit, ability or projectile message; no hitboxes, cooldowns, status effects or rewind.
- Movement is the client's claim with a speed budget (`vox-core::moves`); the server keeps the last
  pose only. One 100 ms world tick.
- Cameras: first person, behind, and the top-down Diablo camera (`client/camera.rs:85-91`). In the
  Diablo camera left click walks and right click places (`client/controls.rs:156-158`).
- The server has a per-cell light field (sky and block light, 0 to 15).

## 2. The core: `vox_core::combat`

Pure, wasm-safe, tested rules in the style of `health.rs` and `moves.rs`.

- **Resources** defined by the realm's ruleset: health, stamina, mana, focus. A realm may rename or drop any.
- **Abilities as data** (`data/abilities.json` or a pack part):

  ```
  { id: "cleave",   style: melee,  cost: {stamina: 20}, time: {cast: 0,   recover: 0.6, cooldown: 4},
    turn: {ap: 2}, shape: arc(90, 2.5 m), effects: [damage(physical, 12..16), knockback(1 m)] }
  { id: "firebolt", style: spell,  cost: {mana: 15},    time: {cast: 0.8, cooldown: 0},
    turn: {ap: 3}, shape: projectile(18 m/s, 0.3 m), effects: [damage(fire, 20), ignite] }
  ```

- **Shapes:** arc, line, circle, cone, projectile, self, target; line of sight by `vox_core::ray`;
  swept boxes by `vox_core::sweep`.
- **Effects:** damage by type, heal, statuses (bleed, slow, root, stun, burn, poison), knockback,
  interrupt, stealth break, and world effects through existing systems: ignite (fire), freeze and
  water (reactions, flow), break or place blocks (under laws).
- **Every ability carries both timings:** seconds for real time, action points for turn-based.
  In M1 only the seconds are used: `turn.ap` is optional in `data/abilities.json`, no ability
  there has it, and the parser (`ability.rs`) reads it but nothing uses it yet.
- **Classes are bundles of abilities.** Classless by default with sample warrior, ranger, mage and
  rogue kits; fixed classes are data too.

## 3. Two modes over the same rules

| | Real time | Turn-based |
| --- | --- | --- |
| Driven by | a 20 to 30 Hz combat tick | the encounter's turn order |
| Timing | cast, recover, cooldown in seconds | action points; cooldown in turns |
| Movement | server-authoritative with prediction | measured moves per AP on the voxel grid |
| Netcode | prediction, rewind, latency hiding | the server checks each action |
| Fits | open worlds, dungeons, PvP | campaign stages, bosses, phones, small self-hosted realms |

Chosen per world, instance, campaign stage or zone. PvP is by zone too, both ways: opt-in zones
(PvP only where turned on) and opt-out zones (PvP everywhere except where turned off), off by
default in a fresh realm. **Encounter bubbles** (turn-based around a fight
inside a real-time open world) are later: joining, fleeing and timing at a bubble's edge are hard and
exploitable in a shared world. Turn-based ships first where the party is the whole world.

## 4. The four styles

**Warrior.** Arcs and cleaves; block and parry (timing windows in real time, reaction AP in
turn-based); stamina; threat so warriors hold NPCs. Real time needs server rewind (about 250 ms of
position history) to check hits at the attacker's view time.

**Ranged.** Projectiles are server entities swept through voxels and bodies; ammunition is items.
Ballistic, visible projectiles over hitscan: they forgive latency, read from above, and make terrain
cover. Height and walls matter because they are real voxels.

**Magic.** Cast times interrupted by damage or stuns; area spells as telegraphs (ground markers
before impact) that are dodged in real time and aimed in turn-based. Elements act on the world
through the fire sim, reactions and flow; spell-made blocks in open worlds decay or are refused by
laws; inside instances anything goes.

**Stealth.** Detection is server-side each tick: an NPC's sight cone x line of sight (voxel ray) x
the light level at the target (the light field) x movement x distance, plus hearing from noise. Lamps
light rooms and can be broken. Backstab, pickpocket (items), lockpick (doors as entities),
distractions. Brains gain `see`, `hear`, `suspicious` and `search`. In turn-based, a hidden status
with checks each turn. In PvP, interest management must not send a hidden player's position.

## 5. Netcode on WebSocket

Stay on WebSocket (runs everywhere, through Cloudflare, Helm and a home router). Design for latency:
telegraphs, wind-ups and travel times; click or tab targeting with assist; no twitch-aim core loop.
Snapshot messages droppable and latest-wins. Server-authoritative movement with client prediction
(`vox-core::body`, already run by agents on the server). A fast combat tick separate from slow
weather, light and water (a tick governor). Hits are decided only by the server. Replication by
interest (a spatial hash) replaces the broadcast of every pose. Consider
WebTransport only if the load tester under packet loss demands it, as an optional second transport.
Turn-based needs none of this.

**Built in M1** (protocol 22):

- **Fast tick.** `Event::Fast` is a 25 Hz beat on the world thread (`--fast-hz`, 10 to 60), beside the
  100 ms tick (`bins/vox-server/src/world/fast.rs`). It steps the walks and combat and sends the poses.
- **Input and Moved.** The client sends numbered move commands (`ToServer::Input`) and predicts from
  them (`crates/vox-world/src/client/predict_move.rs`). The server can step the same commands with the
  shared walk step (`vox-core::movement`) in `bins/vox-server/src/world/walk.rs`, and answers with
  `ToClient::Moved`. `--shadow-walk on` only measures how far the two bodies part.
  `--authoritative-moves` (on by default) makes the server's body the truth; `--shadow-walk` is off by default.
- **Replication by interest.** `bins/vox-server/src/world/replicate.rs` finds who is near with a
  spatial hash. A receiver gets every pose from senders within 32 m, one in three out to its view
  radius, one in six from a raid party member beyond that, and none from others. A client that sends
  no view is sent every pose.
- **Tick governor.** When the 100 ms tick keeps running over its budget,
  `bins/vox-server/src/world/governor.rs` skips its optional steps (weather keyframes, light, fire,
  snow, wetness, decay, water). It does not count the fast tick.
- **Rewind is plumbing.** Position history (`vox-core::history`) and `BodyView::bodies(at_time)` (in
  `bins/vox-server/src/world/combat.rs`) run on the world clock (`clock_s()`, seconds since the world
  started). `Ability` carries no client time, so `bodies` is always asked for the current time and no
  hit is rewound.
- **Seams.** Combat steps on the fast tick, and `bodies(at_time)` reads the history when asked for a
  past time. A knock-back goes into the server's walk, so it moves a player only with
  `--authoritative-moves on`.

**The owner's gate for `--authoritative-moves`.** A real client, in shadow mode
(`--authoritative-moves off --shadow-walk on`, `tools/dev/walk_gate.sh`), keeps
`walk_diverge_max_m` below 0.05 m, with no reseed, on a walk through trees and up and down stairs.
It did not on 2026-12-23; on 2026-12-25 it did in 14 runs of 18 on Home, and since 0.9.2 in all of them
([load test, "Real-client gate"](load-test-2026-12-20.md#real-client-gate), `vox-1eg.22`), so the flag
is on by default. The load bots' figure is not the gate. What is still open with it on is at the top of
`world/walk.rs`.

## 6. NPCs

Health, stats, resistances and ability lists on agents; brain nodes `cast`, `shoot`, `flee`, `kite`,
`guard`, `call_for_help` and the perception nodes; threat tables; loot tables tied to items;
encounters as data on dungeon `mob` markers, scaled by party size.

## 7. Client

Telegraph decals (a ground-projected pass the top-down camera shows clearly); pooled, instanced
projectiles and effects with caps per quality tier; hit reactions, damage numbers, status icons;
resource bars, an ability bar with cooldowns, a target frame, a turn-order bar; in combat left click
targets and attacks, and building moves behind a build-mode toggle.
  As built in M1: damage numbers and the telegraph fill are capped per tier; shots (the wire's cap
  of 64) and hit specks (48) keep one cap for every tier, and arrows are spawned per shot rather
  than pooled; deferred.

## 8. Federation

Rulesets, balance and progression are per realm (ADR 0023). Visitors from another realm play a
character made there. PvP happens only on worlds whose realm allows it, under that realm's rules.

## 9. Build order

1. The core, the ability format, agent health and stats, `ToServer::Ability` resolved on the server,
   loot. In instances first (small, trusted, no PvP).
2. Real-time warrior and ranged: authoritative movement with prediction, the fast tick, rewind,
   projectiles, telegraphs. The bot load tester comes before this step.
3. Magic and its world interplay, under laws.
4. Turn-based mode for instances and campaign stages.
5. Stealth: perception, light-based detection, stealth-aware interest.
6. Open worlds and PvP zones; then optional encounter bubbles.

## As built (M1, Part B)

Melee and ranged fighting in real time. Magic, turn-based play, stealth and PvP are not built.

### Modules

| Where | What it is for |
| --- | --- |
| `crates/vox-core/src/combat/` | Pure rules with no clock: a stamina pool and cooldowns (`pool`), slows and knock-back (`status`), the ability file (`ability`), hit tests and line of sight (`geom`), an ability turned into hits (`resolve`), projectiles (`shot`) |
| `crates/vox-core/src/wire/combat.rs` | The fight's messages and the checks their receivers run |
| `bins/vox-server/src/agents/combat.rs` | Health, abilities, status effects and downtime of agents with a `combat` block |
| `bins/vox-server/src/world/combat.rs` | The one place that decides a hit |
| `crates/vox-world/src/combat.rs` | Combat mode and the abilities the client sends |
| `crates/vox-world/src/combat_hud.rs` | The ability bar, stamina bar and target frame |
| `crates/vox-world/src/combat_fx.rs` | Damage numbers, the hit flash, arrows and bolts |
| `crates/vox-world/src/telegraph.rs` | Where a wind-up will land, drawn on the ground |

### Abilities and kits

`data/abilities.json` has two kits: `warrior` (`cleave`, `shield_bash`, `slam`) and `ranger`
(`shoot`, `power_shot`, `snare`). Every player may use both: the server checks that an ability
exists, not whose kit it is in. The desktop client picks a kit with `--kit <id>` (the default is
`warrior`, and the browser keeps it).

### Messages

`ToServer::Ability { id, aim, target, seq }`, `ToClient::Combat` (a list of events, at most 64) and
`ToClient::Shots` (shots in flight, at most 64; may be dropped). They are part of protocol
22 (`vox_core::wire::PROTOCOL`), as `Input` and `Moved` are (section 5).

### On the server

1. `ability_used` refuses a use with `CombatEvent::Refused` (off, unknown, dead, busy, range, cooldown
   or stamina). Otherwise it starts the cooldown and swing. An ability with a cast time winds up
   first, and the players near are sent a `Telegraph`.
2. Arcs and aimed targets are tested against the server's own bodies. A client never says what it hit.
   Projectiles become shots.
3. `combat_step`, on the fast tick, resolves due wind-ups, starts agents' attacks, flies the shots
   (projectiles), brings stamina back and sends what happened.
4. `apply_hit` lands each hit. A player is hurt only by an agent, and a world's laws may refuse it.
5. `on_agent_died` is the one death hook. It drops the loot (`loot.rs`) and then calls
   `quest_killed` for the killer's account and their party's accounts in this world.

### On the client

`Z` (by default) turns combat mode on and off. It works only in a world with damage and in the view from above,
and has no controller binding. With it off you build as usual. With it on, left click targets and
uses the first ability (hold to repeat), right click uses the second, the number keys use the kit's
abilities and Shift + left click walks. The HUD shows the ability bar, stamina and the target. Hits
show as damage numbers and a flash, and wind-ups as telegraphs on the ground.

### Agents, for content authors

An agent definition fights if it has a `combat` block, for example
`"combat": {"hp": 12, "abilities": ["cleave"], "aggro": 4}` (`crates/vox-core/src/agent.rs`). Other
keys are refused; loot is set in `data/loot.json`.

| Key | Value |
| --- | --- |
| `hp` | Required. A whole number of half-hearts, 1 to 255. A placed agent's `scale` param multiplies it (0.25 to 4; the result stays 1 to 255) |
| `abilities` | Up to 6 ids of `a-z`, `0-9`, `_`, each 1 to 32 characters. An id that is not in the ability file is logged and left out |
| `aggro` | 2 to 64 metres, default 12. It is read and checked, but nothing uses it yet: what an agent notices comes from its brain's senses |
| `respawn` | Seconds until it comes back, 5 to 3600. Without it the agent is gone until the world restarts |

In a brain, `{"ability": "<id>"}` starts an ability if the agent has it, it is ready, no swing is
running and a player is in reach. The node succeeds even when the cast is refused, so a `cooldown`
around it is a ceiling on the rate. The sense `{"health_below": n}` is true when the agent's health
is under `n` (1 to 255, `MAX_HEALTH` in `crates/vox-core/src/brain.rs`). It is false for an agent
with no `combat` block.

### Limits

- A hit on its way to a player who leaves (a wind-up, a shot) misses them: they are not there when it
  lands. Leaving heals nothing ([health.md](health.md), **Leaving and coming back**).
- Damage is in half-hearts, as in [health.md](health.md); a player has 20.
- PvP is off: `pvp_allowed` returns false.
- Combat runs only where damage is on: the world's settings say `"damage": true`, and it is not Limbo.
- A blow's slow is not applied to players, and a wind-up cannot be interrupted.
- Loot tables are `data/loot.json`, owned by the loot module (`vox-core::loot`), not by combat.
- Under `vox-host` an account has one bag per host (`<data>/bags.db`), shared by its worlds.
- A quest reward is paid at most once. A crash at the wrong moment can lose one.
