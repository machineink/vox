# ADR 0006: Vehicles simulated by their driver, checked by the world

- **Status:** proposed
- **Date:** 2026-11-28
- **Decider:** the owner
- **Design:** [vehicles.md](../design/vehicles.md) (including its stress-test results)
- **Beads:** brainstorm `vox-hu8`, stress test `vox-y9f`

## Context

Vox has no vehicles. The first one is a drivable fastback car, and the owner wants it to
drive like a rigid body (suspension, grip, weight), not on rails. The world server is
authoritative for blocks and edits but has no engine: it is a single thread without Bevy, and
it checks player movement only with a distance budget (`vox-core::moves`); clients report
their own positions. The workspace has no physics crate.

The car's look is a close replica of the S550 Mustang Mach 1 the owner photographed, which
touches hard constraint 1 (no trademarked characters).

## Decision

1. **The driver's client runs the car's physics** with `avian3d` 0.8 (Bevy 0.20, no default
   features, no threads). Other clients interpolate the poses they receive.
2. **The world owns the cars**: which exist, who drives each (one driver), and the last good
   state. It checks every car pose against a vehicle move budget plus sense checks (not
   inside solid blocks, no sustained flight, inside the world's bounds), answers a failure
   with a reset, and refuses building and plot actions from a seated player.
3. **Cars are world entities on the wire** with their own messages, not a flag on the player
   pose.
4. **Owner's exception to hard constraint 1:** the car follows the S550's shape with every
   name, badge and logo removed, and is called the Fastback everywhere. Its look lives only
   in two prop recipes, so it can be redrawn without touching code.

## Rationale

- Running the physics on the server would add a heavy tick and a rigid-body dependency to
  the single world thread, plus client prediction and reconciliation of rigid bodies, which
  is hard to get right. Running it on the driver matches how players already move.
- A distance budget alone would make the car a speed hack (35 m/s against 11 for walking);
  the sense checks and the no-building rule take away what a cheater would gain.
- Owning cars on the server lets it free seats, settle two players getting in at once, and
  put back abandoned or lost cars, none of which a flag on the player pose allows.

## Consequences

- A modified client can drive its car impossibly, but only within the budget and checks, and
  cannot build or claim from it.
- Two driven cars cannot push each other physically (each driver simulates only its own car);
  revisit if cars meet often.
- Every future vehicle kind (boats, carts) reuses this split: client physics, server budget.
- The replica's legal exposure is accepted by the owner, not removed; the knowledge base's
  concept records the exception so it is not taken as a precedent for characters.
