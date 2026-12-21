# Combat: one core, real time and turn-based, four styles (proposed)

Status: proposed, 2026-12-19. Nothing here is built. Related: [ADR 0023](../decisions/0023-engine-realms-and-identity.md)
(rulesets are per realm), [campaigns-and-quests.md](campaigns-and-quests.md),
[health.md](health.md) (as built), [ai-navigation.md](ai-navigation.md) (agents and brains).

## 1. What exists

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
interest (a spatial hash) replaces the broadcast of every pose (`world/message.rs:312`). Consider
WebTransport only if the load tester under packet loss demands it, as an optional second transport.
Turn-based needs none of this.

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
